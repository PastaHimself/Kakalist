package com.metrolist.shared.listentogether

import com.metrolist.shared.listentogether.network.TrackInfo
import com.metrolist.shared.playlistimport.RustPlaylistNative

object RustRoomSync {
    @JvmStatic private external fun driftV1(current:Long,target:Long,flags:Int):Long
    @JvmStatic private external fun queueV1(published:Int,local:Int,data:IntArray):IntArray?
    fun policy(path:String?):RoomSyncPolicy? {
        if(path.isNullOrBlank() || !RustPlaylistNative.loadForQueue(path))return null
        return object:RoomSyncPolicy{
            override fun queue(published:List<TrackInfo>,local:List<TrackInfo>,canonical:List<TrackInfo>):List<TrackInfo>?{
                if(listOf(published,local,canonical).any{it.size>1000})return null
                val ids=mutableMapOf<String,Int>();val rows=local+canonical
                val data=(published+rows).map{ids.getOrPut(it.id){ids.size}}.toIntArray()
                val out=try{queueV1(published.size,local.size,data)}catch(_:LinkageError){null}?:return null
                if(out.size>rows.size||out.any{it !in rows.indices})return null
                return out.map{rows[it]}
            }
            override fun correction(current:Long,target:Long,playing:Boolean,synced:Boolean):DriftCorrection?{
                val enc=try{driftV1(current,target,(if(playing)1 else 0) or (if(synced)2 else 0))}catch(_:LinkageError){-1L}
                return when(enc){
                    -1L->null
                    0L->DriftCorrection.None
                    1L->DriftCorrection.Seek(target)
                    else->{val speed=Float.fromBits((enc ushr 32).toInt());val ms=enc and 0xffffffffL
                        if(speed in 0.985f..1.015f && ms in 0L..60000L) DriftCorrection.Soft(speed,ms) else null}
                }
            }
        }
    }
}
