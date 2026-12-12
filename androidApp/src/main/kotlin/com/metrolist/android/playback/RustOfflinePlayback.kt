package com.metrolist.android.playback

import android.content.Context
import android.net.Uri
import android.system.Os
import androidx.media3.common.Player
import com.metrolist.shared.model.SongItem
import com.metrolist.shared.playlistimport.RustOfflineSessionNative
import java.io.File
import java.io.FileOutputStream
import java.security.MessageDigest
import java.util.UUID
import kotlinx.coroutines.*

/** The picker grants short-term access. Only explicitly selected WAV bytes are copied, never URI grants or names. */
internal object RustOfflineCopies {
    const val PREFIX="local_rust_session_"
    private const val LIMIT=32L*1024*1024
    fun root(c:Context):File=File(c.noBackupFilesDir.canonicalFile,"kakalist-offline-v1")
    private fun folder(f:File):File {check(f.canonicalFile==f && (f.isDirectory||f.mkdir()));Os.chmod(f.path,448);return f}
    @Synchronized fun import(c:Context,uris:List<Uri>):String {
        require(uris.size in 1..48 && uris.all{it.scheme=="content"})
        val root=folder(root(c));val dir=folder(File(root,"media"))
        val old=dir.listFiles()?:error("Private folder unavailable");require(old.size<512)
        var bytes=old.sumOf{it.length()};val created=mutableListOf<File>()
        try{
            val refs=uris.map{uri->
                val stage=File.createTempFile("copy-",".part",dir)
                try{
                    val hash=MessageDigest.getInstance("SHA-256");var n=0L
                    c.contentResolver.openInputStream(uri)?.use{input->FileOutputStream(stage).use{out->
                        val b=ByteArray(16384);while(true){val k=input.read(b);if(k<0)break;check(k>0);n+=k;require(n<=LIMIT && bytes+n<=128L*1024*1024);hash.update(b,0,k);out.write(b,0,k)};out.fd.sync()
                    }}?:error("No read grant")
                    val h=ByteArray(12);java.io.DataInputStream(stage.inputStream()).use{it.readFully(h)}
                    require(n>=44 && h.copyOfRange(0,4).contentEquals("RIFF".toByteArray()) && h.copyOfRange(8,12).contentEquals("WAVE".toByteArray()))
                    val name=hash.digest().joinToString(""){ "%02x".format(java.util.Locale.ROOT,it) }+".wav";val dest=File(dir,name)
                    if(!dest.exists()){check(stage.renameTo(dest));Os.chmod(dest.path,384);created+=dest;bytes+=n}
                    name
                }finally{stage.delete()}
            }
            val manifest=File(dir,UUID.randomUUID().toString().replace("-","")+".m3u")
            val stage=File.createTempFile("queue-",".part",dir)
            try{FileOutputStream(stage).use{it.write((refs.joinToString("\n")+"\n").toByteArray());it.fd.sync()};check(stage.renameTo(manifest));Os.chmod(manifest.path,384)}finally{stage.delete()}
            return manifest.name
        }catch(e:Exception){created.forEach{it.delete()};throw e}
    }
    fun local(c:Context,id:String):File?{
        if(!id.startsWith(PREFIX))return null
        val name=id.removePrefix(PREFIX)+".wav";if(!name.matches(Regex("[a-f0-9]{64}\\.wav")))return null
        val p=File(File(root(c),"media"),name)
        return runCatching{p.takeIf{it.isFile&&it.canonicalFile==it}}.getOrNull()
    }
}

/** Captured on the main thread. A pause changes command even when already paused. */
internal data class PrivateTransport(val command: Long, val request: Long, val browse: Long)

/** A queue's new metadata is published before its audio necessarily replaces the old player. */
internal class PrivateSelectionStart(
    private val previousInstance: Long,
    private val explicitFromPaused: Boolean,
    private val selected: SongItem,
    private val issued: PrivateTransport,
) {
    enum class Action { WAIT, ACCEPT, RESUME }
    private var pending = true

    // Called only for a READY backend, before recording duration or acknowledging the selection.
    fun ready(instance: Long, resourceId: String?, occurrence: String?, current: PrivateTransport, wantsPlayback: Boolean): Action {
        if (instance <= 0L || instance == previousInstance || resourceId != selected.id ||
            occurrence != selected.playlistOccurrenceId
        ) return Action.WAIT
        // Warm replacements inherit the previous player's pause. Apply the tap once,
        // never to outgoing audio and never over a newer pause/stop or queue request.
        val resume = pending && previousInstance > 0L && explicitFromPaused && !wantsPlayback && issued == current
        pending = false
        return if (resume) Action.RESUME else Action.ACCEPT
    }
}

/** Owns only the explicit private offline mode; default Exo queue/session/resolver stay unchanged. */
internal class RustOfflinePlayback(private val service:MusicService,private val permitted:()->Boolean){
    private var native:RustOfflineSessionNative?=null;private var job:Job?=null
    private val scope=CoroutineScope(SupervisorJob()+Dispatchers.Main.immediate)
    private var ticket=0L
    fun close(){ticket++;job?.cancel();job=null;native?.close();native=null}
    /** An unavailable browsed set must not retire the current session. Old async browse results cannot replace newer transport. */
    private var browseRequest=0L
    private fun transport() = PrivateTransport(
        service.playbackCommandGeneration, service.player.latestQueuePlaybackRequestId, browseRequest,
    )
    fun launchSaved(id:String,index:Int,done:(Boolean)->Unit){
        if(!com.metrolist.android.BuildConfig.RUST_QUEUE_JNI||!permitted()){done(false);return}
        ++browseRequest;val previous=ticket;val requested=transport()
        scope.launch{
            val rows=withContext(Dispatchers.IO){RustOfflineSessionNative.rows(RustOfflineCopies.root(service),id)}
            if(requested!=transport()||ticket!=previous||!permitted()||rows==null||index !in rows.indices||rows.any{!it.ready}){done(false);return@launch}
            launch("snapshot:"+id,index,done)
        }
    }
    fun launch(manifest:String?,index:Int=0,done:(Boolean)->Unit={}){
        if(!com.metrolist.android.BuildConfig.RUST_QUEUE_JNI||!permitted()){done(false);return}
        close();val key=ticket;val requested=transport()
        job=scope.launch{
            var acquired:RustOfflineSessionNative?=null
            try {
                val root=RustOfflineCopies.root(service)
                // NonCancellable ensures a successfully leased handle is always handed back for cleanup.
                val s=withContext(NonCancellable+Dispatchers.IO){RustOfflineSessionNative.open(root,manifest,index).also{acquired=it}}
                check(s!=null && permitted() && key==ticket && requested==transport());native=s
                val songs=s.names.mapIndexed{i,name->SongItem(RustOfflineCopies.PREFIX+name.removeSuffix(".wav"),"Offline track "+(i+1),null,emptyList(),null,isLocal=true,playlistOccurrenceId="native:${s.snapshot}:$i")}
                val i=s.index;check(i in songs.indices)
                val file=RustOfflineCopies.local(service,songs[i].id)?:error("Unavailable local media")
                val p=service.player
                val previousInstance = p.currentPlaybackInstanceId
                val explicitFromPaused = manifest != null && !p.wantsPlayback
                p.setQueue(songs,i,false,0,false,true)
                p.play(songs[i],Uri.fromFile(file).toString(),manifest!=null)
                val startIntent = PrivateSelectionStart(previousInstance, explicitFromPaused, songs[i], transport())
                var current=i;var opened=false;var restoring=manifest==null;var seek=false;val start=android.os.SystemClock.elapsedRealtime()
                var notified=false
                try{
                    while(isActive&&key==ticket){
                        delay(150);check(permitted())
                        val q=p.queueState.value;val n=q.currentIndex
                        check(n in songs.indices && q.entries.map{it.song.playlistOccurrenceId}==songs.map{it.playlistOccurrenceId})
                        if (!notified) check(android.os.SystemClock.elapsedRealtime() - start < 20000)
                        val occurrence = p.currentSong.value?.playlistOccurrenceId
                        val resourceId = p.currentPlaybackResource.value?.videoId
                        if (p.playbackState != Player.STATE_READY || occurrence != songs[n].playlistOccurrenceId ||
                            resourceId != songs[n].id
                        ) continue
                        if (!notified) {
                            when (startIntent.ready(p.currentPlaybackInstanceId, resourceId, occurrence, transport(), p.wantsPlayback)) {
                                PrivateSelectionStart.Action.WAIT -> continue
                                PrivateSelectionStart.Action.RESUME -> p.resume()
                                PrivateSelectionStart.Action.ACCEPT -> Unit
                            }
                        }
                        if(n!=current){check(!restoring && withContext(Dispatchers.IO){s.select(n)});current=n;opened=false}
                        if(!opened){val d=p.duration.value;if(d<=0)continue;check(withContext(Dispatchers.IO){s.opened(d)});opened=true}
                        if(restoring&&!seek){p.seekTo(s.position);seek=true;continue}
                        val pos=p.getRealtimePositionMs();val paused=!p.isPlaying.value
                        if(restoring){
                            check(android.os.SystemClock.elapsedRealtime()-start<20000)
                            if(kotlin.math.abs(pos-s.position)>400)continue
                            if(s.paused!=paused){if(s.paused)p.pause() else p.resume();continue}
                            restoring=false
                        }
                        check(withContext(Dispatchers.IO){s.sample(pos.coerceAtLeast(0),paused)})
                        if(!notified){done(true);notified=true}
                    }
                }catch(e:CancellationException){throw e}catch(e:Exception){if(!notified)done(false)}
            }catch(e:CancellationException){throw e}catch(e:Exception){if(key==ticket)done(false)}finally{
                acquired?.close();if(native===acquired)native=null
            }
        }
    }
}
