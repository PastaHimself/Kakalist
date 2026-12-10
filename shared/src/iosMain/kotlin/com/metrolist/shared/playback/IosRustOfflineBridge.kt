@file:OptIn(kotlinx.cinterop.ExperimentalForeignApi::class)

package com.metrolist.shared.playback

import com.metrolist.shared.playlistimport.iosOfflineEnabled
import com.metrolist.shared.playlistimport.iosOfflineFrame
import kotlinx.coroutines.*
import platform.Foundation.*

/** Swift supplies only a manifest basename from an explicit document-picker import. No security-scoped bookmark crosses the ABI. */
object IosRustOfflineBridge{
    internal const val PREFIX="local_rust_session_"
    val available:Boolean get()=iosOfflineEnabled
    internal var controller:IosPlaybackController?=null
    internal var handle:String?=null
    private var worker:Job?=null;private var serial=0
    private val scope=CoroutineScope(SupervisorJob()+Dispatchers.Main)
    private val root:String? get()=(NSFileManager.defaultManager.URLsForDirectory(NSApplicationSupportDirectory,NSUserDomainMask).firstOrNull() as? NSURL)?.URLByAppendingPathComponent("kakalist-offline-v1")?.URLByResolvingSymlinksInPath?.path
    internal fun resource(id:String):String?{
        if(!id.startsWith(PREFIX))return null
        val name=id.removePrefix(PREFIX)+".wav";if(!name.matches(Regex("[0-9a-f]{64}\\.wav")))return null
        val dir=root?:return null;val path="$dir/media/$name";val u=NSURL.fileURLWithPath(path)
        if(u.URLByResolvingSymlinksInPath?.path!=path||!NSFileManager.defaultManager.fileExistsAtPath(path))return null
        return u.absoluteString
    }
    private var sample:PrivateIosObservation?=null
    val ready:Boolean get()=available && controller!=null
    val position:Long get()=sample?.position?:-1
    val index:Int get()=sample?.index?:-1
    val paused:Boolean get()=sample?.paused?:true
    fun pauseOrContinue(){if(handle!=null && status=="Active")controller?.togglePlayPause()}
    fun seek(position:Long){if(handle!=null && status=="Active" && position in 0..(sample?.duration?:0))controller?.seekTo(position)}
    fun detach(){sample=null;status="Idle";serial++;worker?.cancel();worker=null;handle?.let{iosOfflineFrame("close\n$it")};handle=null}
    fun start(manifest:String,index:Int){if(manifest.matches(Regex("[0-9a-f]{32}\\.m3u"))&&index in 0..47)launch(manifest,index)}
    fun resume(){launch(null,0)}
    var status:String="Idle";private set
    private fun launch(manifest:String?,index:Int){
        val native=controller?:return;val dir=root?:return
        if(!available||!native.privateModeAllowed()){status="Sharing or remote controls enabled";return}
        detach();val key=serial;status="Opening"
        worker=scope.launch {
            var acquired:String?=null
            try{
                val raw=withContext(NonCancellable+Dispatchers.Default){
                    iosOfflineFrame(if(manifest==null)"restore\n$dir\n\n" else "start\n$dir\n$index\n$manifest")?.also{
                        acquired=it.substringBefore('\n').split(' ').getOrNull(1)
                    }
                }?:error("private session unavailable")
                check(key==serial&&native.privateModeAllowed())
                val rows=raw.split('\n');val h=rows.first().split(' ');check(h.size==9 && h[0]=="v1")
                val id=h[1];handle=id;var idx=h[2].toInt();val names=rows.drop(1);check(names.size==h[3].toInt() && names.size in 1..48 && idx in names.indices)
                var g=h[4].toLong();val pos=h[5].toLong();val dur=h[6].toLong();val paused=h[7]=="1"
                val songs=names.mapIndexed{i,name->require(name.matches(Regex("[a-f0-9]{64}\\.wav")));com.metrolist.shared.model.SongItem(PREFIX+name.removeSuffix(".wav"),"Offline track "+(i+1),null,emptyList(),null,isLocal=true,playlistOccurrenceId="native:${h[8]}:$i")}
                check(native.startPrivate(songs,idx,if(dur>0)pos else 0,if(dur>0)!paused else true))
                var opened=false;var accepted=false;val start=kotlin.time.TimeSource.Monotonic.markNow()
                suspend fun event(op:String,x:Long,y:String=""){val result=withContext(Dispatchers.Default){iosOfflineFrame("$op\n$id\n$g\n$x\n$y")};check(result!=null && result.startsWith("ok "));g=result.substringAfter(' ').toLong()}
                while(isActive && key==serial){
                    delay(150);check(native.privateModeAllowed())
                    val s=native.privateSample(songs)
                    if(s==null){if(accepted)break;check(start.elapsedNow().inWholeSeconds<25);continue}
                    if(s.index!=idx){check(accepted);event("select",s.index.toLong());idx=s.index;opened=false}
                    if(!opened){event("open",s.duration);opened=true}
                    if(!accepted && dur>0 && (kotlin.math.abs(s.position-pos)>400 || s.paused!=paused)){check(start.elapsedNow().inWholeSeconds<25);continue}
                    event("sample",s.position,if(s.paused)"1" else "0");accepted=true;sample=s;status="Active"
                }
            }catch(e:CancellationException){throw e}catch(e:Exception){if(key==serial)status="Unavailable"}finally{
                acquired?.let{iosOfflineFrame("close\n$it")};if(key==serial)handle=null
            }
        }
    }
}
internal data class PrivateIosObservation(val index:Int,val duration:Long,val position:Long,val paused:Boolean)
