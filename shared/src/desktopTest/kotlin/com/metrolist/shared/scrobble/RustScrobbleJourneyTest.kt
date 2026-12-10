package com.metrolist.shared.scrobble

import com.metrolist.shared.deviceconnect.DcScrobbleSession
import com.metrolist.shared.db.daos.PendingScrobbleDao
import com.metrolist.shared.model.SongItem
import com.metrolist.shared.settings.Settings
import com.russhwolf.settings.PropertiesSettings
import java.util.Properties
import kotlinx.coroutines.*
import kotlin.test.*
import org.junit.Assume.assumeTrue

class RustScrobbleJourneyTest {
    private class Memory : PendingScrobbleDao {
        val data=mutableMapOf<String,PendingScrobble>()
        override suspend fun all()=data.values.toList()
        override suspend fun get(id:String)=data[id]
        override suspend fun upsert(scrobbles:List<PendingScrobble>){scrobbles.forEach{data[it.id]=it}}
        override suspend fun importLegacy(scrobbles:List<PendingScrobble>){scrobbles.forEach{data.putIfAbsent(it.id,it)}}
        override suspend fun remove(id:String){data.remove(id)}
        override suspend fun clear(provider:ScrobbleProvider){data.entries.removeIf{it.value.provider==provider}}
    }

    @Test fun nativePolicyOriginalManagerMockDeliveryAndThrottling()=runBlocking {
        val path=System.getenv("KAKALIST_TEST_PLAYLIST_JNI")
        assumeTrue(!path.isNullOrBlank())
        val native=assertNotNull(RustScrobbleNative.policy(path))
        val fakeStore=Memory()
        val scope=CoroutineScope(SupervisorJob()+Dispatchers.Unconfined)
        Settings.replaceSharedForTest(Settings(PropertiesSettings(Properties())))
        PendingScrobbleStore.daoForTest=fakeStore
        try{
            val provider=ScrobbleProvider.LISTEN_BRAINZ
            ScrobbleSessions.connectListenBrainz("fixture-user","NOT-A-CREDENTIAL","https://unused.invalid")
            val account=assertNotNull(ScrobbleSessions.current(provider))
            var submissions=0;var now=1000L;var deliver=false
            fun manager(policy:ScrobblePolicy?)=ScrobbleManager(scope,{now},false,
                accountsOverride={listOf(account)},submitOverride={_,_,track,_,_,_,_->assertEquals("Fixture",track);submissions++;if(deliver)Result.success(Unit) else Result.failure(IllegalStateException("mock offline"))},
                nowPlayingOverride={_,_->error("unexpected now-playing")},persistenceDispatcher=Dispatchers.Unconfined,policy=policy)
            val rust=manager(native);val legacy=manager(null)
            rust.minSongDuration=30;rust.scrobbleDelayPercent=0.5f;rust.scrobbleDelaySeconds=240
            val song=SongItem("synthetic","Fixture",null,emptyList(),null,duration=120)
            for(d in listOf<Long?>(null,-1,0,10,29,30,59,60,61,120,479,480,481,100000))
                for(f in listOf(0f,0.3333f,0.5f,1f)){rust.scrobbleDelayPercent=f;assertEquals(legacy.scrobbleThresholdMs(song.copy(duration=d)),rust.scrobbleThresholdMs(song.copy(duration=d)))}
            for(a in 1..15)for(s in listOf(-1,0,8,Int.MIN_VALUE,Int.MAX_VALUE))for(delay in listOf(null,10L,90_000L,86_400_000L))
                assertEquals(legacy.nextAttemptAt(a,delay,s),rust.nextAttemptAt(a,delay,s))
            rust.scrobbleDelayPercent=0.5f
            val session=DcScrobbleSession(song.id,2L,59999L,false,false)
            rust.scrobbleSessionIfThresholdReached(song,session)
            rust.scrobbleSessionIfThresholdReached(song,session.copy(accumulatedPlayedMs=60000,pending=true))
            rust.scrobbleSessionIfThresholdReached(song,session.copy(accumulatedPlayedMs=60000,completed=true))
            assertEquals(0,submissions)
            rust.scrobbleSessionIfThresholdReached(song,session.copy(accumulatedPlayedMs=60000))
            assertEquals(1,submissions)
            val pending=fakeStore.all().single();assertEquals(1,pending.attemptCount)
            assertEquals(legacy.nextAttemptAt(1,null,pending.id.hashCode()),pending.nextAttemptAtMs)
            now=pending.nextAttemptAtMs-1;deliver=true
            rust.retryPendingScrobbles();assertEquals(1,submissions)
            now++;rust.retryPendingScrobbles();assertEquals(2,submissions);assertTrue(fakeStore.all().isEmpty())
            rust.retryPendingScrobbles();assertEquals(2,submissions)
            rust.setReportingEnabled(false,null,false);rust.scrobbleSessionIfThresholdReached(song,session.copy(accumulatedPlayedMs=65000))
            assertEquals(2,submissions)
            ScrobbleSessions.disconnect(provider)
            Unit
        }finally{scope.cancel();PendingScrobbleStore.daoForTest=null;Settings.replaceSharedForTest(null)}
    }
}
