package com.metrolist.desktop.search

import com.metrolist.desktop.ui.screens.dispatchPlayableSearchItem
import com.metrolist.innertubex.InnerTube
import com.metrolist.shared.api.YouTubeRepository
import com.metrolist.shared.model.*
import com.metrolist.shared.settings.Settings
import com.russhwolf.settings.PropertiesSettings
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.client.plugins.contentnegotiation.ContentNegotiation
import io.ktor.http.*
import io.ktor.serialization.kotlinx.json.json
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import org.junit.After
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import java.util.Properties

class DesktopRustSearchTest {
    @Before fun setup() { Settings.replaceSharedForTest(Settings(PropertiesSettings(Properties()))) }
    @After fun teardown() { Settings.replaceSharedForTest(null) }
    private fun engine(): SearchPagePlanner {
        val path = System.getenv("KAKALIST_TEST_RUST_BIN")
        assumeTrue("migration target supplies a compiled binary", path != null)
        return requireNotNull(DesktopRustSearch.configured(path))
    }
    private fun row(id: String, title: String) =
        """{"musicResponsiveListItemRenderer":{"playlistItemData":{"videoId":"$id"},"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"$title"}]}}}]}}"""
    private fun response(): String {
        val rows = listOf(row("aaaaaaaaaaa", "First"), row("aaaaaaaaaaa", "Do not replace"), row("bbbbbbbbbbb","Second")).joinToString(",")
        return """{"contents":{"sectionListRenderer":{"contents":[{"musicShelfRenderer":{"contents":[$rows],"continuations":[{"nextContinuationData":{"continuation":"cursor-test"}}]}}]}}}"""
    }
    @Test fun providerPageToActualClickHandoff() = runBlocking {
        val native = engine()
        var calls=0
        val spy=SearchPagePlanner { rows, episodes, next, used ->
            ++calls
            assertEquals(listOf("aaaaaaaaaaa","aaaaaaaaaaa","bbbbbbbbbbb"),rows.map { it.id })
            native.select(rows,episodes,next,used)
        }
        val client=HttpClient(MockEngine { request ->
            check(request.url.encodedPath.endsWith("/search"))
            check(request.headers[HttpHeaders.Cookie] == null && request.headers[HttpHeaders.Authorization] == null)
            respond(response(), HttpStatusCode.OK,headersOf(HttpHeaders.ContentType,"application/json"))
        }) { install(ContentNegotiation){json(Json { ignoreUnknownKeys=true })} }
        try {
            val repository = YouTubeRepository(InnerTube(client,retryDelay={}))
            suspend fun get(planner: SearchPagePlanner?) = repository.searchFiltered("fixture",SearchFilter.SONG,recordSearchHistory=false,allowOfflineFallback=false,planner=planner)
            val baseline=get(null)
            val result=get(spy)
            assertEquals(1,calls); assertEquals(baseline,result)
            assertEquals(listOf("First","Second"),result.items.map { it.title })
            assertEquals("cursor-test",result.continuation)
            var handoff=""
            assertTrue(dispatchPlayableSearchItem(result.items[1], emptyList()){ song, queue -> handoff=song.id;assertNull(queue) })
            assertEquals("bbbbbbbbbbb",handoff)
            Settings.shared.blockedSongIds = "bbbbbbbbbbb"
            assertEquals(listOf("aaaaaaaaaaa"), get(spy).items.map { it.id })
        } finally {client.close()}
    }
    @Test fun invalidResultsAndFailuresFallBackButCancellationPropagates() = runBlocking {
        val engine=engine()
        val one=SongItem("a","One",null, emptyList(),null)
        val two=one.copy(id="b",title="Two")
        val items=listOf(one,two,one.copy(title="Duplicate"))
        val original=selectSearchPage(items,null,"next",false,null)
        assertEquals(listOf(one,two),original.items)
        for (planner in listOf(engine, SearchPagePlanner { _,_,_,_-> error("engine unavailable") }, SearchPagePlanner { _,_,_,_-> SearchSelection(emptyList(),true) })) {
            assertEquals(original, selectSearchPage(items,null,"next",false,planner))
        }
        assertNull(selectSearchPage(items,null,"next",true,engine).continuation)
        val episode=EpisodeItem("a","Later episode with an existing ID",null)
        val playableEpisode=EpisodeItem("new","New episode",null)
        val mixed=listOf(one,episode,playableEpisode,two)
        assertEquals(listOf(playableEpisode),selectSearchPage(mixed,SearchFilter.EPISODE,null,false,engine).items)
        assertEquals(selectSearchPage(mixed,SearchFilter.SONG,null,false,null),selectSearchPage(mixed,SearchFilter.SONG,null,false,engine))
        assertThrows(CancellationException::class.java) {
            runBlocking {selectSearchPage(items,null,null,false,SearchPagePlanner { _,_,_,_-> throw CancellationException("cancel") })}
        }
        Unit
    }
    /** Optional live transport probe: new client, in-memory settings, no database/auth state, no remote history writes. */
    @Test fun liveSignedOutProviderResultCanReachClickHandoff() = runBlocking {
        assumeTrue("separate network probe; not a deterministic CI gate", System.getenv("KAKALIST_TEST_ANONYMOUS_SEARCH") == "1")
        val engine=engine()
        var calls=0
        val spy=SearchPagePlanner { rows, episodes, next, used -> calls++;engine.select(rows,episodes,next,used) }
        val client=HttpClient { install(ContentNegotiation){ json(Json{ignoreUnknownKeys=true}) } }
        try {
            val page=YouTubeRepository(InnerTube(client,retryDelay={})).searchFiltered("Beethoven Symphony No. 5", SearchFilter.SONG, recordSearchHistory=false,allowOfflineFallback=false,planner=spy)
            assertFalse(page.onlineSearchFailed)
            assertTrue(calls>0)
            val song=page.items.filterIsInstance<SongItem>().first()
            assertTrue(dispatchPlayableSearchItem(song,emptyList()){selected,_-> assertEquals(song.id,selected.id)})
            println("Anonymous provider returned ${page.items.size} items; Rust processed the result, and the first song reached the desktop click handoff. No media bytes tested.")
        } finally {client.close()}
    }
}
