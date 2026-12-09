package com.metrolist.shared.scrobble

import com.metrolist.shared.playlistimport.RustPlaylistNative

/** All account/session checks, submission, and storage stay in the platform manager. */
object RustScrobbleNative {
    @JvmStatic private external fun thresholdV1(duration:Long, minimum:Int, fraction:Float, cap:Int):Long
    @JvmStatic private external fun retryV1(now:Long, attempt:Int, retryAfter:Long, jitterMs:Int):Long

    internal fun policy(path:String?):ScrobblePolicy? {
        if(path.isNullOrBlank() || !RustPlaylistNative.loadForQueue(path)) return null
        return object:ScrobblePolicy {
            override fun threshold(duration:Long,minimum:Int,fraction:Float,cap:Int)=
                safe{thresholdV1(duration,minimum,fraction,cap)}
            override fun retry(now:Long,attempt:Int,retryAfter:Long?,seed:Int)=
                safe{retryV1(now,attempt,retryAfter?:0L,(seed and Int.MAX_VALUE)%10000)}
        }
    }
    private inline fun safe(call:()->Long):Long?=try{call().takeIf{it>=0}}catch(_:LinkageError){null}
    fun manager(scope:kotlinx.coroutines.CoroutineScope,path:String?)=ScrobbleManager(scope,policy(path))
}
