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
        data class Card(val id:String,val count:Int)
        data class Page(val cards:List<Card>,val more:Boolean)
        data class Row(val occurrence:Int,val sameAs:Int,val ready:Boolean)
        private val idPattern=Regex("[a-f0-9]{64}")
        fun saved(root:File,after:String="",libraryPath:String?=null):Page?=runCatching{
            require(after.isEmpty()||idPattern.matches(after));check(RustPlaylistNative.loadForQueue(libraryPath))
            if(!root.exists())return@runCatching Page(emptyList(),false)
            val lines=requireNotNull(request("lists1",root.absolutePath,after)).lines();require(lines[0] in listOf("lists1 0","lists1 1") && lines.size<=25)
            val rows=lines.drop(1).map{val a=it.split(" ");require(a.size==2 && idPattern.matches(a[0]) && a[0]>after);Card(a[0],a[1].toInt().also{n->require(n in 1..48)})}
            require(rows.zipWithNext().all{(a,b)->a.id<b.id});Page(rows,lines[0]=="lists1 1")
        }.getOrNull()
        fun rows(root:File,id:String,libraryPath:String?=null):List<Row>?=runCatching{
            require(idPattern.matches(id));check(RustPlaylistNative.loadForQueue(libraryPath))
            val lines=requireNotNull(request("rows1",root.absolutePath,id)).lines();require(lines[0]=="rows1" && lines.size in 2..49)
            lines.drop(1).mapIndexed{i,line->val a=line.split(" ");require(a.size==3&&a[0].toInt()==i&&a[1].toInt() in 0..i&&a[2] in listOf("0","1"));Row(i,a[1].toInt(),a[2]=="1")}
        }.getOrNull()
        class Pairing internal constructor(
            val set: String,
            val occurrence: Int,
            val support: Int,
            internal val proof: String,
        )
        class Related internal constructor(val picks: List<Pairing>, val partial: Boolean)

        /** Read-only. Call with runInterruptible on a worker, never during startup. */
        fun related(root: File, id: String, seed: Int, libraryPath: String? = null): Related? = runCatching {
            require(idPattern.matches(id) && seed in 0..47)
            check(RustPlaylistNative.loadForQueue(libraryPath))
            val lines = requireNotNull(request("related1", root.absolutePath, id, seed.toString())).lines()
            val header = lines.first()
            require(lines.size in 1..7 && header in listOf("related1 $seed 0", "related1 $seed 1"))
            val picks = lines.drop(1).map { line ->
                val row = line.split(' ')
                require(row.size == 4 && idPattern.matches(row[0]) && row[0] != id && idPattern.matches(row[3]))
                Pairing(row[0], row[1].toInt().also { require(it in 0..47) },
                    row[2].toInt().also { require(it in 1..64) }, row[3])
            }
            require(picks.distinctBy { it.set to it.occurrence }.size == picks.size)
            Related(picks, header.endsWith(" 1"))
        }.getOrNull()

        /** Validate the exact pair and occurrence again immediately before playback. */
        fun isCurrent(root: File, id: String, seed: Int, pick: Pairing, libraryPath: String? = null): Boolean =
            idPattern.matches(id) && seed in 0..47 && RustPlaylistNative.loadForQueue(libraryPath) &&
                request("relatedCheck1", root.absolutePath, id, seed.toString(), pick.set,
                    pick.occurrence.toString(), pick.proof) == "ok"

        fun open(root:File,manifest:String?,index:Int=0,libraryPath:String?=null):RustOfflineSessionNative? {
            if(!RustPlaylistNative.loadForQueue(libraryPath))return null
            val saved=manifest?.startsWith("snapshot:")==true
            val value=if(saved)manifest!!.removePrefix("snapshot:").also{if(!idPattern.matches(it))return null} else manifest.orEmpty()
            val response=request(if(saved)"saved1" else if(manifest==null)"restore" else "start",root.absolutePath,if(manifest!=null)index.toString() else "",value)?:return null
            val rows=response.split('\n');val h=rows.first().split(' ');val names=rows.drop(1)
            return runCatching{
                require(h.size==9&&h[0]=="v1"&&names.size==h[3].toInt()&&names.size in 1..48&&names.all{it.matches(Regex("[a-f0-9]{64}\\.wav"))})
                require(idPattern.matches(h[8]) && h[2].toInt() in names.indices && (!saved || h[8]==value && h[2].toInt()==index))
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
