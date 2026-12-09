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
    @Test fun publicBrowseOnlyAcceptsSignedOutUnparameterizedRoots() = runBlocking {
        val bin=System.getenv("KAKALIST_TEST_SEARCH_PAGES")
        assumeTrue("requires compiled synthetic native transport",bin!=null)
        val engine=requireNotNull(DesktopAnonymousSearch.configuredBrowse(bin))
        var kotlinCalls=0
        var nativeCalls=0
        val original="""{"contents":{"sectionListRenderer":{"contents":[{"musicShelfRenderer":{"title":{"runs":[{"text":"Charts"}]},"contents":[${row("aaaaaaaaaaa","First")},${row("aaaaaaaaaaa","Duplicate")},${row("bbbbbbbbbbb","Second")}]}}]}}}"""
        val client=HttpClient(MockEngine { kotlinCalls++;respond(original,HttpStatusCode.OK,headersOf(HttpHeaders.ContentType,"application/json")) }) {
            install(ContentNegotiation){json(Json {ignoreUnknownKeys=true})}
        }
        try {
            val tube=InnerTube(client,retryDelay={});tube.useLoginForBrowse=false
            val repo=YouTubeRepository(tube)
            val spy=AnonymousPublicBrowse { id,v,hl,gl-> nativeCalls++;engine.page(id,v,hl,gl) }
            val expected=repo.getBrowsePageData("FEmusic_charts",title="Exact",loadAllPages=false)
            assertEquals(1,kotlinCalls)
            for(id in listOf("FEmusic_charts","FEmusic_new_releases")){
                val page=repo.getBrowsePageData(id,title="Exact",loadAllPages=false,publicBrowse=spy)
                assertEquals(expected,page);assertEquals(listOf("First","Duplicate","Second"),page.sections.single().items.map{it.title})
            }
            assertEquals(1,kotlinCalls);assertEquals(2,nativeCalls)
            Settings.shared.blockedSongIds="bbbbbbbbbbb"
            val blocked=repo.getBrowsePageData("FEmusic_charts",loadAllPages=false,publicBrowse=spy)
            assertFalse(blocked.sections.flatMap{it.items}.any{it.id=="bbbbbbbbbbb"})
            val before=nativeCalls
            repo.getBrowsePageData("FEmusic_new_releases",params="opaque",loadAllPages=false,publicBrowse=spy)
            repo.getBrowsePageData("FEmusic_home",loadAllPages=false,publicBrowse=spy)
            tube.cookie="PREF=fixture"
            repo.getBrowsePageData("FEmusic_charts",loadAllPages=false,publicBrowse=spy)
            assertEquals(before,nativeCalls)
            tube.cookie=null
            val last=kotlinCalls
            assertThrows(AnonymousSearchRefused::class.java){runBlocking{repo.getBrowsePageData("FEmusic_charts",loadAllPages=false,publicBrowse=AnonymousPublicBrowse{_,_,_,_->throw AnonymousSearchRefused(429)})}}
            assertEquals(last,kotlinCalls)
        } finally {client.close()}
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
    @Test fun nativeTransportRulesAndFallbackAreAccountSafe() = runBlocking {
        val planner=engine()
        val command=DesktopAnonymousSearch.command(java.io.File("/not-executed-test-engine"))
        assertTrue(command.environment().keys.all { it == "SystemRoot" && System.getProperty("os.name").startsWith("Windows",true) })
        assertEquals(listOf(java.io.File("/not-executed-test-engine").absolutePath,"bridge-anon-search-v2"),command.command())
        var requests=0
        val client=HttpClient(MockEngine {
            requests++
            respond(response(), HttpStatusCode.OK,headersOf(HttpHeaders.ContentType,"application/json"))
        }) {install(ContentNegotiation){json(Json {ignoreUnknownKeys=true})}}
        try {
            val tube=InnerTube(client,retryDelay={})
            val repo=YouTubeRepository(tube)
            suspend fun get(transport: AnonymousSongSearch?, history: Boolean=false, filter: SearchFilter=SearchFilter.SONG) =
                repo.searchFiltered("fixture",filter,recordSearchHistory=history,allowOfflineFallback=false,planner=planner,anonymousTransport=transport)
            var nativeCalls=0
            val ok=AnonymousSongSearch { q,v,hl,gl ->nativeCalls++;assertEquals("fixture",q);assertTrue(v.isNotBlank()&&hl.isNotBlank()&&gl==tube.locale.gl);response()}
            val baseline=get(null); val prior=requests
            assertEquals(baseline,get(ok));assertEquals(1,nativeCalls);assertEquals(prior,requests)
            for (bad in listOf(AnonymousSongSearch{_,_,_,_-> null}, AnonymousSongSearch{_,_,_,_->"invalid json"}, AnonymousSongSearch{_,_,_,_->error("not available")})) {
                val before=requests
                assertEquals(baseline,get(bad));assertEquals(before+1,requests)
            }
            for (status in listOf(401,403,429)){
                val before=requests
                assertTrue(runCatching{get(AnonymousSongSearch{_,_,_,_->throw AnonymousSearchRefused(status)})}.isFailure)
                assertEquals(before,requests)
            }
            val before=nativeCalls
            get(ok,history=true);get(ok,filter=SearchFilter.VIDEO)
            tube.cookie="TEST_SESSION=synthetic-no-account"
            get(ok)
            assertEquals(before,nativeCalls)
        } finally {client.close()}
        Unit
    }
    @Test fun nativeFilteredPagingIsScopedAndReachesExistingQueuePolicy() = runBlocking {
        val path=System.getenv("KAKALIST_TEST_SEARCH_PAGES")
        assumeTrue("requires the Rust protocol fixture executable",path!=null)
        val pages=DesktopAnonymousSearch.configured(path) as AnonymousPagedSearch
        var legacy=0
        val client=HttpClient(MockEngine { legacy++
            check(it.url.parameters["continuation"]=="legacy-only")
            respond("""{"continuationContents":{"musicShelfContinuation":{"contents":[]}}}""",HttpStatusCode.OK,headersOf(HttpHeaders.ContentType,"application/json"))
        }){install(ContentNegotiation){json(Json {ignoreUnknownKeys=true})}}
        try{
            val tube=InnerTube(client,retryDelay={})
            val repo=YouTubeRepository(tube)
            suspend fun get(q:String="fixture",f:SearchFilter=SearchFilter.SONG,c:String?=null,history:Boolean=false)=
                repo.searchFiltered(q,f,continuation=c,recordSearchHistory=history,allowOfflineFallback=false,planner=engine(),anonymousTransport=pages)
            val song=get();val h=requireNotNull(song.continuation)
            assertTrue(h.startsWith(RUST_ANON_CURSOR_PREFIX));assertFalse(h.contains("native-page-2"))
            assertEquals(listOf("First","Second"),song.items.map{it.title})
            val video=get(f=SearchFilter.VIDEO);assertNotEquals(h,video.continuation)
            assertTrue(get(f=SearchFilter.ALBUM).items.single() is AlbumItem)
            assertTrue(get(f=SearchFilter.ARTIST).items.single() is ArtistItem)
            for(f in listOf(SearchFilter.COMMUNITY_PLAYLIST,SearchFilter.FEATURED_PLAYLIST))assertTrue(get(f=f).items.single() is PlaylistItem)
            assertTrue(get(f=SearchFilter.PODCAST).items.single() is PodcastItem)
            assertTrue(get(f=SearchFilter.EPISODE).items.single() is EpisodeItem)
            assertEquals("PROFILE_fixture",get(f=SearchFilter.PROFILE).items.single().id)
            assertTrue(runCatching{get(f=SearchFilter.VIDEO,c=h)}.isFailure)
            assertTrue(runCatching{get(q="fixture-other",c=h)}.isFailure)
            assertTrue(runCatching{get(c=h,history=true)}.isFailure)
            tube.cookie="MOCK=unused";assertTrue(runCatching{get(c=h)}.isFailure);tube.cookie=""
            assertTrue(runCatching{get(c=h)}.isFailure)
            val current=requireNotNull(get().continuation);assertNotEquals(h,current)
            val next=get(c=current);assertEquals(listOf("Second","Third"),next.items.map{it.title})
            assertEquals(current,next.continuation) // shared ViewModel stops on the repeated handle rather than issuing the page forever.
            assertTrue(dispatchPlayableSearchItem(next.items.last(),emptyList()){item,_->assertEquals("ccccccccccc",item.id)})
            Settings.shared.blockedSongIds="ccccccccccc";assertEquals(listOf("Second"),get(c=current).items.map{it.title})
            assertEquals(0,legacy)
            get(c="legacy-only");assertEquals(1,legacy)
            val scope=AnonymousQueryScope("fixture",SearchFilter.SONG,"1.0","en","US")
            var clock=0L
            val expiring=DesktopAnonymousSearch.Paged(now={clock}){_,_->response()}
            val first=requireNotNull(expiring.page(scope,null))
            val token=Regex("kakalist-anon-v2:[A-Za-z0-9-]+").find(first)!!.value
            assertEquals("cursor-test",expiring.resolve(scope,token));assertNull(expiring.resolve(scope.copy(hl="fi"),token))
            clock=java.util.concurrent.TimeUnit.MINUTES.toNanos(6);assertNull(expiring.resolve(scope,token))
        }finally{client.close()}
        Unit
    }

    /** Separate, explicit manual smoke: exactly one first page and at most one continuation. */
    @Test fun liveSignedOutVideoTabAndOneNativeContinuation() = runBlocking {
        assumeTrue("manual two-request maximum",System.getenv("KAKALIST_TEST_NATIVE_PAGE_LIVE")=="1")
        val transport=requireNotNull(DesktopAnonymousSearch.configured(System.getenv("KAKALIST_TEST_RUST_BIN")))
        var kotlinHttp=0
        val client=HttpClient(MockEngine {kotlinHttp++;error("No Kotlin network in strict native smoke")}){install(ContentNegotiation){json(Json {ignoreUnknownKeys=true})}}
        try{
            val repo=YouTubeRepository(InnerTube(client,retryDelay={}))
            suspend fun page(c:String?=null)=repo.searchFiltered("Beethoven Symphony No. 5",SearchFilter.VIDEO,continuation=c,recordSearchHistory=false,allowOfflineFallback=false,planner=engine(),anonymousTransport=transport)
            val first=page();assertTrue(first.items.isNotEmpty());val cursor=requireNotNull(first.continuation)
            assertTrue(cursor.startsWith(RUST_ANON_CURSOR_PREFIX));val second=page(cursor);assertTrue(second.items.isNotEmpty())
            assertTrue(second.items.any{v->first.items.none{it.id==v.id}});assertEquals(0,kotlinHttp)
            assertTrue(dispatchPlayableSearchItem(second.items.filterIsInstance<SongItem>().first(),emptyList()){_,_->})
            println("Actual signed-out Video tab: first="+first.items.size+", second="+second.items.size+", Kotlin HTTP=0. No media fetched.")
        }finally{client.close()}
    }

    @Test fun liveNativeHttpsSearchWithoutKotlinNetworkOrCredentials() = runBlocking {
        assumeTrue("separate anonymous network smoke", System.getenv("KAKALIST_TEST_ANONYMOUS_SEARCH") == "1")
        val planner=engine()
        val transport=requireNotNull(DesktopAnonymousSearch.configured(System.getenv("KAKALIST_TEST_RUST_BIN")))
        var projections=0
        val projectionSpy=AnonymousSongSearch {q,v,hl,gl->
            val safe=requireNotNull(transport.firstPage(q,v,hl,gl))
            check(listOf("responseContext","visitorData","trackingParams","feedbackToken","loggingDirectives").none(safe::contains))
            projections++;safe
        }
        var legacyCalls=0
        val client=HttpClient(MockEngine { legacyCalls++; error("Kotlin HTTP transport must not run in Rust network proof") }) {
            install(ContentNegotiation){json(Json{ignoreUnknownKeys=true})}
        }
        try{
            val page=YouTubeRepository(InnerTube(client,retryDelay={})).searchFiltered("Beethoven Symphony No. 5",SearchFilter.SONG,recordSearchHistory=false,allowOfflineFallback=false,planner=planner,anonymousTransport=projectionSpy)
            assertTrue(page.items.isNotEmpty()); assertEquals(0,legacyCalls);assertEquals(1,projections)
            val song=page.items.filterIsInstance<SongItem>().first()
            assertTrue(song.id.isNotBlank() && song.title.isNotBlank() && song.artists.isNotEmpty())
            assertTrue(dispatchPlayableSearchItem(song,emptyList()){ selected,_->assertEquals(song.id,selected.id)})
            println("Rust HTTPS delivered ${page.items.size} sanitized provider results to desktop; Kotlin HTTP calls: $legacyCalls; media bytes not requested.")
        } finally{client.close()}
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
