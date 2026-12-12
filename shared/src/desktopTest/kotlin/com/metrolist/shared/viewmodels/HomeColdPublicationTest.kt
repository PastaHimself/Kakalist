package com.metrolist.shared.viewmodels

import androidx.compose.ui.unit.dp
import com.metrolist.shared.model.HomeSection
import com.metrolist.shared.model.SongItem
import com.metrolist.shared.model.YTItem
import com.metrolist.shared.settings.BlockedContent
import com.metrolist.shared.settings.Settings
import com.metrolist.shared.ui.screens.HomeContentText
import com.metrolist.shared.ui.screens.HomeShelfBuilder
import com.metrolist.shared.viewmodels.HomeViewModel.HomeUiState
import com.russhwolf.settings.MapSettings
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.withContext
import java.util.concurrent.Executors
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertNotSame
import kotlin.test.assertSame
import kotlin.test.assertTrue

class HomeColdPublicationTest {
    private val songs = List(24) { SongItem("track-$it", "Track $it", null, emptyList(), null) }

    private fun fixture(block: suspend (Settings) -> Unit) {
        val prior = Settings.sharedOverrideForTest()
        val settings = Settings(MapSettings())
        Settings.replaceSharedForTest(settings)
        try {
            runBlocking { block(settings) }
        } finally {
            Settings.replaceSharedForTest(prior)
        }
    }

    @Test
    fun firstPagePreparesOffUiAndRetainsOnlyTheCurrentUnfilteredPage() = fixture { settings ->
        val flow = MutableStateFlow(HomeUiState(isLoading = true))
        val sections = List(8) { HomeSection("Shelf $it", songs, isListStyle = true) }
        var preparations = 0
        val retained = mutableListOf<HomeUiState>()
        Executors.newSingleThreadExecutor().asCoroutineDispatcher().use { ui ->
            val uiThread = withContext(ui) { Thread.currentThread() }
            val published = flow.publishPrimaryHome(
                publicationMutex = Mutex(),
                libraryIsCurrent = { true },
                publishOn = ui,
                isCurrent = {
                    // Simulate edits after the worker completed, just before publication.
                    assertSame(uiThread, Thread.currentThread())
                    when (preparations) {
                        1 -> flow.value = flow.value.copy(speedDialPinnedIds = listOf("pin"))
                        2 -> settings.blockedSongIds = "track-3"
                        3 -> BlockedContent.notifyChanged()
                    }
                    true
                },
                prepare = { base ->
                    assertNotSame(uiThread, Thread.currentThread())
                    preparations++
                    base.primaryHomeContentLoaded(sections, emptyList(), emptyList()).copy(quickPicks = songs)
                },
            ) {
                assertSame(uiThread, Thread.currentThread())
                retained += it
            }
            assertTrue(published)
        }
        assertEquals(4, preparations)
        assertEquals(songs, retained.single().quickPicks)
        assertEquals(listOf("pin"), flow.value.speedDialPinnedIds)
        assertEquals(songs.filterNot { it.id == "track-3" }, flow.value.quickPicks)
        assertFalse(flow.value.isLoading)
    }

    @Test
    fun supersededOrCancelledPageCannotPopulateTheUiOrCache() = fixture {
        val original = HomeUiState(isLoading = true)
        val flow = MutableStateFlow(original)
        Executors.newSingleThreadExecutor().asCoroutineDispatcher().use { ui ->
            var generation = 1
            assertFalse(
                flow.publishPrimaryHome(
                    publicationMutex = Mutex(),
                    libraryIsCurrent = { true },
                    publishOn = ui,
                    isCurrent = { generation == 1 },
                    prepare = {
                        generation++ // A refresh supersedes the first page while the worker is preparing it.
                        it.copy(quickPicks = songs)
                    },
                ) { error("retained superseded page") },
            )
            assertSame(original, flow.value)
            assertFailsWith<CancellationException> {
                flow.publishPrimaryHome(
                    publicationMutex = Mutex(),
                    libraryIsCurrent = { true },
                    publishOn = ui,
                    isCurrent = { true },
                    prepare = { throw CancellationException() },
                ) {
                    error("retained cancelled page")
                }
            }
        }
        assertSame(original, flow.value)
    }

    @Test
    fun newLibraryRevisionRejectsThePreparedPageBeforeItCanOverwriteTheLibrary() = fixture {
        val initial = HomeUiState(isLoading = true)
        val flow = MutableStateFlow(initial)
        var revision = 0L
        val mutex = Mutex()
        Executors.newSingleThreadExecutor().asCoroutineDispatcher().use { ui ->
            assertFailsWith<HomeLibraryRevisionChangedException> {
                flow.publishPrimaryHome(
                    publicationMutex = mutex,
                    libraryIsCurrent = {
                        assertTrue(mutex.isLocked)
                        isCurrentHomeLibraryRevision(0L, revision)
                    },
                    publishOn = ui,
                    isCurrent = { true },
                    prepare = {
                        assertFalse(mutex.isLocked)
                        revision++
                        it.copy(quickPicks = songs)
                    },
                ) { error("retained stale library") }
            }
        }
        assertSame(initial, flow.value)
    }

    @Test
    fun cacheCoalescesConcurrentEditsAndHandsSustainedChurnBackToTheCollector() = fixture {
        val initial = HomeUiState(quickPicks = songs)
        val flow = MutableStateFlow(initial)
        val newer = initial.copy(speedDialPinnedIds = listOf("pin"))
        var encodes = 0
        val stored = mutableListOf<String?>()
        val uiThread = Thread.currentThread()
        assertTrue(
            flow.persistLatestHomePage(
                compatible = { it.quickPicks == songs },
                encode = {
                    assertNotSame(uiThread, Thread.currentThread())
                    if (++encodes == 1) flow.value = newer
                    it.speedDialPinnedIds.joinToString()
                },
                store = { page, payload ->
                    assertSame(newer, page)
                    stored += payload
                },
            ),
        )
        assertEquals(2, encodes)
        assertEquals("pin", stored.single())
        encodes = 0
        assertFalse(
            flow.persistLatestHomePage(
                compatible = { true },
                encode = {
                    flow.value = it.copy(speedDialPinnedIds = listOf("pin-${++encodes}"))
                    "stale"
                },
                store = { _, _ -> error("stale pin edit persisted") },
            ),
        )
        assertEquals(2, encodes)
        assertFalse(
            flow.persistLatestHomePage(
                compatible = { it.sessionKey == null },
                encode = {
                    flow.value = it.copy(sessionKey = "other")
                    "stale"
                },
                store = { _, _ -> error("cross-session snapshot persisted") },
            ),
        )
    }

    @Test
    fun visibilityDecodesOnlyOnceUntilChangedAndKeepsLegacyMigration() = fixture { settings ->
        assertTrue(settings.shouldShowHomeSection("default"))
        settings.homeSectionVisibility = "old:false,another:true"
        assertFalse(settings.shouldShowHomeSection("new", legacyKey = "old"))
        val decoded = settings.getHomeSectionVisibilityMap()
        repeat(64) {
            assertSame(decoded, settings.getHomeSectionVisibilityMap())
            assertFalse(settings.shouldShowHomeSection("new"))
        }
        settings.toggleHomeSectionVisibility("new", true)
        assertTrue(settings.shouldShowHomeSection("new"))
        assertFalse(settings.shouldShowHomeSection("old"))
        settings.homeSectionVisibility = "{invalid"
        assertTrue(settings.shouldShowHomeSection("new"))
    }

    @Test
    fun firstLayoutDoesNotRescanSourcesForEverySortComparison() = fixture {
        var scans = 0
        val shelves = List(8) { i ->
            val rows = listOf<YTItem>(songs[i])
            val counted = object : List<YTItem> by rows {
                override fun containsAll(elements: Collection<YTItem>): Boolean {
                    scans++
                    return rows.containsAll(elements)
                }
            }
            HomeSection("Shelf $i", counted, isListStyle = true)
        }
        val text = HomeContentText(
            "Moods", "Speed dial", "Releases", "Similar", "Podcasts", "Charts", "Albums", "Editorial",
            "Recap", "Shuffle", "Play", "Keep listening", "Picks", "Forgotten", "Loading", "Retry", "Unavailable",
        )
        val state = HomeUiState(data = shelves, sections = shelves.reversed())
        val built = HomeShelfBuilder.build(state, text, 380.dp)
        assertEquals(shelves.map { it.title }, built.map { it.title })
        assertEquals(songs.take(8), built.flatMap { it.items })
        assertTrue(scans <= 2 * shelves.size, "Expected at most two source resolutions per shelf, got $scans")
    }
}
