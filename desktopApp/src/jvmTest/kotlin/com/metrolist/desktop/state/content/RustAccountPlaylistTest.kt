package com.metrolist.desktop.state.content

import com.metrolist.innertubex.InnerTube
import com.metrolist.shared.api.YouTubeRepository
import com.metrolist.shared.model.*
import com.metrolist.shared.playlist.AccountPlaylistPolicy
import com.metrolist.shared.playlist.RustAccountPlaylistNative
import com.metrolist.shared.settings.Settings
import com.russhwolf.settings.PropertiesSettings
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.client.plugins.contentnegotiation.ContentNegotiation
import io.ktor.http.*
import io.ktor.http.content.TextContent
import io.ktor.serialization.kotlinx.json.json
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.*
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.util.Properties
import kotlin.random.Random

class RustAccountPlaylistTest {
    private fun real():AccountPlaylistPolicy {
        val path=System.getenv("KAKALIST_TEST_PLAYLIST_JNI");assumeTrue(path!=null)
        return requireNotNull(RustAccountPlaylistNative.configured(path))
    }
    @Test fun realPlannerMatchesExistingPreviewAndRejectsAliasedPlans(){
        val native=real();val rng=Random(37);var nativeResults=0
        val counted=object:AccountPlaylistPolicy by native {
            override fun moves(order:IntArray,selected:IntArray)=native.moves(order,selected)?.also{nativeResults++}
        }
        var cases=0
        for(n in 2..10)repeat(72){
            val songs=(0 until n).map{SongItem("same-video-${it%2}","Same title",null, emptyList(),null,playlistSetVideoId="fake-occ-$it")}
            val sections:Map<String,List<YTItem>> = mapOf("header" to emptyList(),"songs" to songs)
            val from=rng.nextInt(n);val to=rng.nextInt(n);val selected=songs.indices.filter{rng.nextBoolean()}.toSet()+from
            val target=songs.moveSelection(from,to,selected);val moving=selected.map{songs[it]}.toSet()
            val baseline=sections.reorderPlaylistSongs(target,moving)
            assertEquals(baseline,sections.reorderPlaylistSongs(target,moving,counted));cases++
            val malicious=object:AccountPlaylistPolicy by native{override fun moves(order:IntArray,selected:IntArray)=listOf(-1 to n)}
            assertEquals(baseline,sections.reorderPlaylistSongs(target,moving,malicious))
        }
        assertEquals(648,cases);assertEquals(cases,nativeResults)
    }

    @Test fun twoSyntheticProfilesKeepOnlyScopedPickerMetadataAndRejectLateCallbacks() {
        val path=System.getenv("KAKALIST_TEST_PLAYLIST_JNI");assumeTrue(path!=null)
        val native=requireNotNull(RustAccountPlaylistNative.refreshGuard(path))
        val cache=ProfilePlaylistCache(native)
        fun rows(name:String)=listOf(PlaylistItem("same-id",name,"https://invalid.example/private",author="creator",playEndpointParams="not-stored"))
        val a=cache.begin("fixture-a");assertTrue(cache.store(a,rows("A list")))
        val old=cache.begin("fixture-a");val b=cache.begin("fixture-b")
        assertTrue(cache.view("fixture-a").isEmpty());assertTrue(cache.view("fixture-b").isEmpty())
        assertFalse(cache.store(old,rows("A late")));assertTrue(cache.store(b,rows("B list")))
        val a2=cache.begin("fixture-a");assertFalse(cache.store(old,rows("A stale after A-B-A")))
        val item=cache.view("fixture-a").single();assertEquals("A list",item.title);assertNull(item.thumbnail);assertNull(item.playEndpointParams)
        assertTrue(cache.store(a2,rows("A updated")));cache.begin("fixture-b");assertEquals("B list",cache.view("fixture-b").single().title)
        cache.purge();assertTrue(cache.view("fixture-b").isEmpty());assertFalse(cache.store(b,rows("after signout")))
        cache.begin("fixture-a");assertTrue(cache.view("fixture-a").isEmpty())
        assertFalse(native(7,1,8,1));assertFalse(native(7,1,7,2));assertTrue(native(7,1,7,1))
    }
    @Test fun scopedPickerDoesNotConsultUnownedSourcesEvenWhenSignedOutOrEmpty() {
        val path = System.getenv("KAKALIST_TEST_PLAYLIST_JNI"); assumeTrue(path != null)
        val cache = ProfilePlaylistCache(requireNotNull(RustAccountPlaylistNative.refreshGuard(path)))
        var legacyReads = 0
        fun visible(profile: String?, isolated: Boolean) = pickerSource(isolated, {
            cache.view(profile).map { it.title }
        }, { legacyReads++; listOf("legacy-unscoped-title") })
        val a = cache.begin("A")
        assertTrue(cache.store(a, listOf(PlaylistItem("shared", "A only", null))))
        assertEquals(listOf("A only"), visible("A", true))
        cache.begin("B")
        assertTrue(visible("B", true).isEmpty())
        cache.purge()
        assertTrue(visible(null, true).isEmpty())
        assertEquals(0, legacyReads)
        assertEquals(listOf("legacy-unscoped-title"), visible(null, false))
        assertEquals(1, legacyReads)
    }
    @Test fun delayedSyntheticRefreshCannotRepopulateAProfileAfterSwitchOrEviction() {
        val path=System.getenv("KAKALIST_TEST_PLAYLIST_JNI");assumeTrue(path!=null)
        val cache=ProfilePlaylistCache(requireNotNull(RustAccountPlaylistNative.refreshGuard(path)))
        val a=cache.begin("a");val started=java.util.concurrent.CountDownLatch(1)
        val release=java.util.concurrent.CountDownLatch(1);val pool=java.util.concurrent.Executors.newSingleThreadExecutor()
        try{
            val rows=listOf(PlaylistItem("id","Original",null))
            assertTrue(cache.store(a,rows))
            val late=pool.submit<Boolean>{started.countDown();check(release.await(5,java.util.concurrent.TimeUnit.SECONDS));cache.store(a,rows)}
            assertTrue(started.await(5,java.util.concurrent.TimeUnit.SECONDS))
            repeat(8){i->val t=cache.begin("other-$i");assertTrue(cache.store(t,listOf(PlaylistItem("id","Other $i",null))))}
            cache.begin("a");assertTrue(cache.view("a").isEmpty())
            release.countDown();assertFalse(late.get(5,java.util.concurrent.TimeUnit.SECONDS));assertTrue(cache.view("a").isEmpty())
        }finally{release.countDown();pool.shutdownNow()}
    }
    @Test fun onlySyntheticAuthenticatedWritesAndNoRetryAfterAmbiguousAck()=runBlocking {
        val native=real()
        var sent=0;var checks=0
        var content="""{"status":"STATUS_SUCCEEDED"}"""
        var code=HttpStatusCode.OK
        val client=HttpClient(MockEngine{ request ->
            sent++
            check(request.url.encodedPath.endsWith("/playlist/edit") || request.url.encodedPath.endsWith("/browse/edit_playlist"))
            val body=Json.parseToJsonElement((request.body as TextContent).text).jsonObject
            assertEquals("PLsynthetic",body["playlistId"]?.jsonPrimitive?.content)
            val action=body.getValue("actions").jsonArray.single().jsonObject
            assertTrue(action.toString().contains("fake-occ-a"));assertTrue(action.toString().contains("fake-occ-b"))
            respond(content,code,headersOf(HttpHeaders.ContentType,"application/json"))
        }){install(ContentNegotiation){json(Json{ignoreUnknownKeys=true})}}
        val tube=InnerTube(client,retryDelay={})
        val spy=object:AccountPlaylistPolicy by native {
            override fun acknowledges(http:Int,category:Int)=native.acknowledges(http,category).also{checks++}
        }
        Settings.replaceSharedForTest(Settings(PropertiesSettings(Properties())))
        try{
            val repo=YouTubeRepository(tube)
            suspend fun move(p:AccountPlaylistPolicy=spy,id:String="VLPLsynthetic")=repo.movePlaylistSong(id,"fake-occ-a","fake-occ-b",p)
            assertTrue(move().isFailure);assertEquals(0,sent)
            tube.replaceSession("SAPISID=synthetic-never-valid",null,"synthetic","0",true)
            assertTrue(move(id="VLLM").isFailure);assertEquals(0,sent)
            val good=move();assertTrue(good.exceptionOrNull()?.toString(),good.isSuccess);assertEquals(1,sent)
            content="""{"status":"STATUS_FAILED"}"""
            val fakeSuccess=object:AccountPlaylistPolicy by native{override fun acknowledges(http:Int,category:Int)=true}
            assertTrue(move(fakeSuccess).isFailure);assertEquals(2,sent)
            content="""{}""";assertTrue(move().isFailure);assertEquals(3,sent)
            content="""{"status":"STATUS_SUCCEEDED"}"""
            val noNative=object:AccountPlaylistPolicy by native{override fun acknowledges(http:Int,category:Int):Boolean?=null}
            assertTrue(move(noNative).isSuccess);assertEquals(4,sent)
            val veto=object:AccountPlaylistPolicy by native{override fun acknowledges(http:Int,category:Int)=false}
            assertTrue(move(veto).isFailure);assertEquals(5,sent)
            code=HttpStatusCode.Forbidden;content="denied fixture";assertTrue(move().isFailure);assertEquals(6,sent)
            assertEquals(2,checks)
        }finally{tube.close();client.close();Settings.replaceSharedForTest(null)}
    }
}
