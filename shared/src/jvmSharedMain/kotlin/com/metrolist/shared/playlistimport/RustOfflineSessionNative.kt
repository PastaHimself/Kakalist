package com.metrolist.shared.playlistimport

import java.io.Closeable
import java.io.File

/** Pointer-free, bounded bundled JNI. Android supplies its own no-backup directory, never an intent-supplied path. */
class RustOfflineSessionNative private constructor(
    private val handle:Long,val index:Int,val names:List<String>,private var generation:Long,
    val position:Long,val duration:Long,val paused:Boolean,val snapshot:String,
):Closeable {
    companion object {
        @JvmStatic private external fun requestV1(frame:ByteArray):ByteArray?
        private fun request(vararg fields:String):String? = runCatching{
            require(fields.all{'\n' !in it && '\r' !in it})
            val data=fields.joinToString("\n").toByteArray(Charsets.UTF_8);require(data.size<=8192)
            val reply=requestV1(data)?:return null;require(reply.size<=8192);reply.toString(Charsets.US_ASCII)
        }.getOrNull()
        fun open(root:File,manifest:String?,index:Int=0,libraryPath:String?=null):RustOfflineSessionNative? {
            if(!RustPlaylistNative.loadForQueue(libraryPath))return null
            val response=request(if(manifest==null)"restore" else "start",root.absolutePath,if(manifest!=null) index.toString() else "",manifest?:"")?:return null
            val rows=response.split('\n');val h=rows.first().split(' ');val names=rows.drop(1)
            return runCatching{
                require(h.size==9&&h[0]=="v1"&&names.size==h[3].toInt()&&names.size in 1..48&&names.all{it.matches(Regex("[a-f0-9]{64}\\.wav"))})
                RustOfflineSessionNative(h[1].toLong(),h[2].toInt(),names,h[4].toLong(),h[5].toLong(),h[6].toLong(),h[7]=="1",h[8])
            }.getOrNull()
        }
    }
    @Synchronized private fun event(op:String,x:Long,y:String=""):Boolean{
        val r=request(op,handle.toString(),generation.toString(),x.toString(),y)?.split(' ')?:return false
        if(r.size!=2||r[0]!="ok")return false;generation=r[1].toLongOrNull()?:return false;return true
    }
    fun opened(duration:Long)=event("open",duration)
    fun sample(position:Long,paused:Boolean)=event("sample",position,if(paused)"1" else "0")
    fun select(index:Int)=event("select",index.toLong())
    @Synchronized override fun close(){request("close",handle.toString())}
}
