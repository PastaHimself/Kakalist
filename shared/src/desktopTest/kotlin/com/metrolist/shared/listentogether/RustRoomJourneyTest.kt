package com.metrolist.shared.listentogether

import com.metrolist.shared.listentogether.network.*
import com.metrolist.listentogether.codec.MessageCodec
import com.metrolist.shared.model.SongItem
import com.metrolist.shared.settings.Settings
import com.russhwolf.settings.MapSettings
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import kotlinx.coroutines.*
import kotlin.test.*
import kotlin.random.Random
import org.junit.Assume.assumeTrue

/** Separate host/guest phase fixtures use production codec, revision filter, reducer and sync policy.
 * No rooms, WebSockets, accounts, audio devices or other people are contacted here. */
class RustRoomJourneyTest {
    @Test fun twoFixturePeersConvergeOnDuplicatesAndRecoverClockAcrossWireFrames(){
        val path=System.getenv("KAKALIST_TEST_PLAYLIST_JNI");assumeTrue(!path.isNullOrBlank())
        val native=assertNotNull(RustRoomSync.policy(path));val host=RoomSyncDecisions(native);val guest=RoomSyncDecisions(native)
        fun track(id:Int,title:String)=TrackInfo("track-$id",title,"fixture",duration=90000)
        val original=listOf(track(1,"one"),track(2,"two"),track(1,"one again"))
        val local=original+track(3,"host extra")
        val canonical=listOf(track(2,"server two"),track(4,"guest extra"),track(1,"server one"),track(1,"server duplicate"))
        val joined=host.host(original,local,canonical)
        assertEquals(reconcileHostQueue(original,local,canonical),joined)
        assertEquals(listOf("server two","guest extra","server one","server duplicate","host extra"),joined.map{it.title})
        val send=MessageCodec();val receive=MessageCodec();val filter=PlaybackRevisionFilter()
        var state=RoomState("TEST","fixture",emptyList(),isPlaying=false,position=0,lastUpdate=0,queue=original)
        fun deliver(action:PlaybackActionPayload){
            val (type,bytes)=receive.decode(send.encode(MessageTypes.PLAYBACK_ACTION,action))
            val decoded=receive.decodePayload(type,bytes) as PlaybackActionPayload
            if(filter.accept(decoded.revision))state=ListenTogetherProtocolReducer.reduce(state,decoded)
        }
        deliver(PlaybackActionPayload(PlaybackActions.SYNC_QUEUE,queue=joined,revision=7))
        deliver(PlaybackActionPayload(PlaybackActions.SYNC_QUEUE,queue=emptyList(),revision=6))
        assertEquals(joined,state.queue)
        deliver(PlaybackActionPayload(PlaybackActions.PLAY,position=5000,revision=8,serverTime=1000))
        assertEquals(DriftCorrection.None,guest.guest(4970,state.position,state.isPlaying,true))
        val soft=assertIs<DriftCorrection.Soft>(guest.guest(5200,state.position,state.isPlaying,true));assertTrue(soft.speed<1f)
        assertEquals(DriftCorrection.Seek(5000),guest.guest(2000,state.position,state.isPlaying,true))
        deliver(PlaybackActionPayload(PlaybackActions.PAUSE,position=7000,revision=9,serverTime=3000))
        assertEquals(DriftCorrection.Seek(7000),guest.guest(6600,state.position,state.isPlaying,true))
        val rng=Random(8237)
        repeat(750){
            fun list(mark:String)=List(rng.nextInt(11)){i->track(rng.nextInt(5),"$mark-$i")}
            val p=list("p");val l=list("l");val c=list("c")
            // Direct native result (not fallback), compares full TrackInfo including metadata occurrence choice.
            assertEquals(reconcileHostQueue(p,l,c),assertNotNull(native.queue(p,l,c)))
        }
        for(d in -900..900)for(playing in listOf(false,true))for(sync in listOf(false,true)){
            assertEquals(driftCorrection(1000,1000L+d,playing,sync),assertNotNull(native.correction(1000,1000L+d,playing,sync)))
        }
        val tooMany=List(1001){track(0,"same")};assertNull(native.queue(tooMany,emptyList(),emptyList()))
        assertEquals(emptyList(),host.host(tooMany,emptyList(),emptyList()))
    }

    @Test fun realGuestManagerConsumesNativeDecisionAndRejectsStaleWireSeek()=runBlocking {
        val path=System.getenv("KAKALIST_TEST_PLAYLIST_JNI");assumeTrue(!path.isNullOrBlank())
        val native=assertNotNull(RustRoomSync.policy(path));var corrections=0
        val observed=object:RoomSyncPolicy by native {
            override fun correction(current:Long,target:Long,playing:Boolean,synced:Boolean)=
                native.correction(current,target,playing,synced)?.also{corrections++}
        }
        Settings.replaceSharedForTest(Settings(MapSettings()))
        val caller=CoroutineScope(SupervisorJob()+Dispatchers.Unconfined)
        val client=HttpClient(MockEngine{error("Room must not perform any HTTP")})
        val fake=ListenTogetherManagerLifecycleTest.FakePlayback()
        val seeks=mutableListOf<Long>()
        val port=object:ListenTogetherPlayback by fake{
            override suspend fun seekToFromRemote(positionMs:Long){seeks+=positionMs;fake.positionMs.value=positionMs}
        }
        val song=SongItem("t","Fixture",null,emptyList(),null)
        val track=TrackInfo("t","Fixture","",duration=90000)
        fake.currentSong.value=song;fake.queue.value=listOf(song);fake.durationMs.value=90000
        val manager=ListenTogetherManager(callerScope=caller,httpClientProvider={client},playback=port,
            resolver=ListenTogetherTrackResolver{song},monotonicClockMs={1000L},wallClockMs={1000L},
            timestampFormatter={it.toString()},codecDispatcher=Dispatchers.Unconfined,
            sessionPersistenceEnabled=false,syncPolicy=observed)
        try{
            val initial=RoomState("TEST","host",emptyList(),currentTrack=track,isPlaying=false,position=0,lastUpdate=0)
            manager.handleReconnected(ReconnectedPayload("TEST","guest",initial,false))
            assertEquals(ListenTogetherRoomRole.GUEST,manager.role.value)
            val codec=MessageCodec()
            suspend fun play(rev:Long,position:Long){manager.handleBinary(codec.encode(MessageTypes.SYNC_PLAYBACK,
                PlaybackActionPayload(PlaybackActions.PLAY,trackId="t",position=position,revision=rev)))}
            val before=corrections;play(5,5500)
            assertTrue(corrections>before);assertEquals(5500L,seeks.last())
            val n=seeks.size;val c=corrections;play(4,19000)
            assertEquals(n,seeks.size);assertEquals(c,corrections);assertEquals(5L,manager.roomState.value?.revision)
        }finally{manager.close();client.close();caller.cancel();Settings.replaceSharedForTest(null)}
    }
}
