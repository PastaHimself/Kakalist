package com.metrolist.shared.playlist

import com.metrolist.shared.playlistimport.RustPlaylistNative

object RustAccountPlaylistNative {
    @JvmStatic private external fun evaluateV1(op:Int,n:Int,args:IntArray):IntArray?
    fun configured(path:String?):AccountPlaylistPolicy? {
        if(path.isNullOrBlank() || !RustPlaylistNative.loadForQueue(path))return null
        return object:AccountPlaylistPolicy {
            private fun call(op:Int,n:Int,args:IntArray):IntArray? =
                try {evaluateV1(op,n,args)} catch(_:LinkageError){null}
            override fun moves(order:IntArray,selected:IntArray):List<Pair<Int,Int>>? {
                if(order.size>2048||selected.size>order.size)return null
                val out=call(1,order.size,order+selected)?:return null
                if(out.size%2!=0 || out.size>selected.size*2)return null
                return out.asList().chunked(2).map{it[0] to it[1]}
            }
            override fun acknowledges(http:Int,category:Int):Boolean? =
                when(call(2,0,intArrayOf(http,category))?.singleOrNull()){1->true;0->false;else->null}
        }
    }
}
