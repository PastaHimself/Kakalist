package com.metrolist.shared.cast

import java.util.concurrent.atomic.AtomicIntegerArray
import kotlin.test.*
import org.junit.Assume.assumeTrue

class RustFcastJourneyTest {
    @Test fun realReceiverReconnectReplayAndReplacementUseNativeDecisions(){
        val path=System.getenv("KAKALIST_TEST_PLAYLIST_JNI");assumeTrue(!path.isNullOrBlank())
        val native=assertNotNull(RustFcast.policy(path));val seen=AtomicIntegerArray(6)
        val watched=FcastNumeric {op,v,a,b,c,d->native.evaluate(op,v,a,b,c,d)?.also{seen.incrementAndGet(op)}}
        CastProtocolTest().fcastTcpReceiverScenario(watched)
        for(op in 1..5)assertTrue(seen[op]>0,"native operation $op did not run")
        for(flags in 0..31)for(d in listOf(0L,58499,58500,60000,61500,62500))for(p in listOf(0L,4999,5000,5001,58499,58500,60100)){
            val old=flags and 4!=0;val ended=old||castPlaybackEndedNearDuration(flags and 1!=0,flags and 2!=0,p,d)
            val accepted=isCurrentFcastPlaybackUpdate(flags and 8!=0,ended,60000,d,0,p,flags and 16!=0)
            val expected=(if(accepted)1 else 0) or (if(ended)2 else 0) or (if(ended&&!old)4 else 0)
            assertEquals(expected,native.evaluate(5,flags,60000,d,0,p))
        }
    }
}
