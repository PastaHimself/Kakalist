package com.metrolist.shared.cast

import com.metrolist.shared.playlistimport.RustPlaylistNative

internal fun interface FcastNumeric {
    fun evaluate(op:Int,value:Int,a:Long,b:Long,c:Long,d:Long):Int?
}
internal object RustFcast {
    @JvmStatic private external fun numericV1(op:Int,value:Int,a:Long,b:Long,c:Long,d:Long):Long
    fun policy(path:String?):FcastNumeric? {
        if(path.isNullOrBlank()||!RustPlaylistNative.loadForQueue(path))return null
        return FcastNumeric { op,value,a,b,c,d ->
            try { numericV1(op,value,a,b,c,d).takeIf{it in Int.MIN_VALUE.toLong()..Int.MAX_VALUE.toLong()}?.toInt() }
            catch(_:LinkageError){null}
        }
    }
}
