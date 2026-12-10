@file:Suppress("DEPRECATION", "DEPRECATION_ERROR")
package com.metrolist.shared.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.LifecycleRegistry
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.metrolist.shared.model.ArtistTiny
import com.metrolist.shared.model.SongItem
import com.metrolist.shared.settings.Settings
import com.metrolist.shared.viewmodels.HomeViewModel.HomeUiState
import com.russhwolf.settings.MapSettings
import java.io.File
import kotlin.test.*

@OptIn(ExperimentalComposeUiApi::class)
class KakalistHomeEditionTest {
    private val songs = listOf("After the rain", "Meridian", "Midsummer").mapIndexed { i, t ->
        SongItem("fixture$i", t, null, listOf(ArtistTiny(null, listOf("Night Ferry", "Atlas Room", "Hana Vale")[i])), null)
    }
    private fun shelf(items: List<SongItem>) = HomeShelf("source", "Quick picks", items, HomeShelfStyle.SONG_LIST)
    @Test fun spotlightRespectsAvailabilityAndSourceOrder() {
        val excluded = songs[1].copy(isUnavailable = true)
        val shelves = listOf(shelf(listOf(excluded, songs[0], songs[0], songs[2])))
        assertEquals(listOf(songs[0], songs[2]), homeEditionCovers(shelves) { true }.map { it.item })
        assertTrue(homeEditionCovers(shelves) { false }.isEmpty())
        assertTrue(homeEditionCovers(emptyList()) { true }.isEmpty())
    }

    @Test fun renderPhoneHomeAndActivateItsActions() {
        val previous = Settings.sharedOverrideForTest()
        Settings.replaceSharedForTest(Settings(MapSettings()))
        try {
            val owner = object : LifecycleOwner {
                override val lifecycle = LifecycleRegistry.createUnsafe(this).apply { currentState = Lifecycle.State.RESUMED }
            }
            val text = HomeContentText("Moods","Speed dial","Releases","Similar","Podcasts","Charts","Albums",
                "Editorial","Recap","Shuffle","Play","Keep listening","Picks","Forgotten","Loading","Retry","Unavailable")
            for ((width, fontScale) in listOf(320 to 1.3f, 393 to 1f)) for (dark in listOf(false, true)) {
                var opened = ""
                var menu = ""
                var library = false
                val scene = ImageComposeScene(width, 780, Density(1f, fontScale), LayoutDirection.Ltr) {
                    CompositionLocalProvider(LocalLifecycleOwner provides owner) {
                        MaterialTheme(colorScheme = if (dark) darkColorScheme() else lightColorScheme()) {
                            Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.surface)) {
                                HomeContent(
                                    uiState = HomeUiState(quickPicks = songs), text = text, shelves = listOf(shelf(songs)),
                                    onItemClick = { opened = it.id }, onItemLongClick = { menu = it.id },
                                    currentSongId = mutableStateOf(null), isPlaying = mutableStateOf(false),
                                    editorialHome = true, header = {
                                        item { KakalistHomeMasthead { library = true } }
                                    },
                                )
                            }
                        }
                    }
                }
                try {
                    val bytes = scene.render().use { img -> requireNotNull(img.encodeToData()).use { it.bytes } }
                    fun walk(n: SemanticsNode): List<SemanticsNode> = listOf(n) + n.children.flatMap(::walk)
                    val nodes = scene.semanticsOwners.flatMap { walk(it.rootSemanticsNode) }
                    fun SemanticsNode.hasText(t: String) = config.getOrNull(SemanticsProperties.Text)?.any { it.text == t } == true
                    val button = nodes.first { it.hasText(songs[0].title) && it.config.getOrNull(SemanticsActions.OnLongClick) != null }
                    assertTrue(button.boundsInRoot.width >= 48 && button.boundsInRoot.height >= 48)
                    assertTrue(button.config[SemanticsActions.OnClick].action!!.invoke())
                    assertTrue(button.config[SemanticsActions.OnLongClick].action!!.invoke())
                    assertEquals(songs[0].id, opened); assertEquals(opened, menu)
                    val lib = nodes.single { it.hasText("Library") && it.config.getOrNull(SemanticsActions.OnClick) != null }
                    assertTrue(lib.boundsInRoot.height >= 48); assertTrue(lib.config[SemanticsActions.OnClick].action!!.invoke()); assertTrue(library)
                    assertTrue(nodes.any { it.hasText("Home") && it.config.contains(SemanticsProperties.Heading) })
                    assertTrue(nodes.any { it.hasText("Spotlight") && it.config.contains(SemanticsProperties.Heading) })
                    System.getenv("KAKALIST_HOME_PROOF")?.let { dir -> File(dir, "home-$width-${if (dark) "night" else "day"}.png").apply { parentFile.mkdirs(); writeBytes(bytes) } }
                } finally { scene.close() }
            }
        } finally { Settings.replaceSharedForTest(previous) }
    }
}
