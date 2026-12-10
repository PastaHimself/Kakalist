package com.metrolist.desktop.ui.screens

import com.metrolist.desktop.state.playback.PlayerState
import java.util.concurrent.*
import javax.swing.SwingUtilities

/** Decide on the EDT using the live transport and user command generation, never a stale actor sample. */
internal enum class OfflineRestoreAction { FOLLOW_LIVE, SEEK, WAIT, PAUSE, PLAY }
internal fun offlineRestoreAction(expected:Long,live:Long,issued:Boolean,position:Long,target:Long,
                                  livePaused:Boolean,savedPaused:Boolean):OfflineRestoreAction=when {
    live!=expected -> OfflineRestoreAction.FOLLOW_LIVE
    !issued -> OfflineRestoreAction.SEEK
    kotlin.math.abs(position-target)>400 -> OfflineRestoreAction.WAIT
    livePaused==savedPaused -> OfflineRestoreAction.FOLLOW_LIVE
    savedPaused -> OfflineRestoreAction.PAUSE
    else -> OfflineRestoreAction.PLAY
}

/** The application's original Java Sound player supplies observations; the Rust service owns the durable cursor. */
internal class DesktopOfflineSession(private val deck:OfflineDeck, request:String):AutoCloseable {
    private val proc=deck.engine.sessionProcess()
    private val writer=proc.outputStream.bufferedWriter(Charsets.US_ASCII)
    private val reader=proc.inputStream.bufferedReader(Charsets.US_ASCII)
    private val actor=Executors.newSingleThreadScheduledExecutor{r->Thread(r,"offline-session-clock").apply{isDaemon=true}}
    private val watchdog=Executors.newSingleThreadScheduledExecutor{r->Thread(r,"offline-session-watchdog").apply{isDaemon=true}}
    val id:String;var index:Int;val count:Int;private var generation:Long
    val position:Long;val duration:Long;val paused:Boolean
    val queue:OfflineDeckQueue
    private var opened=false;private var seekIssued=false;private var tracking=false;private var ticks=0;private val created=System.nanoTime()
    private var restoreIntent=0L
    @Volatile private var closed=false
    init{
        try{
            require(request=="restore" || Regex("start [0-9a-f]{64} [0-9]{1,3}").matches(request))
            val fields=exchange(request).split(' ');require(fields.size==9 && fields[0]=="v1")
            id=fields[1];require(Regex("[0-9a-f]{64}").matches(id));index=fields[2].toInt();count=fields[3].toInt();generation=fields[4].toLong();position=fields[5].toLong();duration=fields[6].toLong();paused=fields[7]=="1"
            require(count in 1..512 && index in 0 until count && generation>0 && position in 0..duration)
            require(Regex("[0-9a-f]{64}").matches(fields[8]));queue=deck.queue(id,index,fields[8]);require(queue.songs.size==count)
        }catch(e:Throwable){close();throw e}
    }
    private fun exchange(cmd:String):String{
        val timer=watchdog.schedule({proc.destroyForcibly()},3,TimeUnit.SECONDS)
        try{
            writer.write(cmd);writer.newLine();writer.flush()
            val s=StringBuilder();while(s.length<256){val c=reader.read();check(c>=0);if(c==10)return s.toString();check(c in 32..126);s.append(c.toChar())};error("Oversize reply")
        }finally{timer.cancel(false)}
    }
    private fun event(msg:String){val r=exchange(msg).split(' ');check(r.size==2 && r[0]=="ok");generation=r[1].toLong()}
    fun connect(onFailure:()->Unit){
        check(SwingUtilities.isEventDispatchThread());check(!PlayerState.keepsCanonicalMedia()&&!PlayerState.castManager.state.value.isConnected)
        PlayerState.playTrack(queue.songs[index],queue.songs,songsOnly=true,shuffleModeEnabled=false,startIndex=index,startPlayingOverride=duration==0L)
        // A later user Play/Pause/Seek must win even between our audio observation and EDT dispatch.
        restoreIntent=PlayerState.explicitPlaybackGeneration
        actor.scheduleWithFixedDelay({if(!closed)runCatching{poll()}.onFailure{close();SwingUtilities.invokeLater(onFailure)}},100,120,TimeUnit.MILLISECONDS)
    }
    private data class Sample(val index:Int,val duration:Long,val position:Long,val paused:Boolean)
    private fun <T> ui(f:()->T):T{val t=FutureTask(f);SwingUtilities.invokeLater(t);return t.get(2,TimeUnit.SECONDS)}
    private fun poll(){
        val s=ui{
            check(!PlayerState.keepsCanonicalMedia()&&!PlayerState.castManager.state.value.isConnected)
            val q=PlayerState.queue.state.value;val i=q.currentIndex
            val expected=queue.songs.getOrNull(i)?.playlistOccurrenceId
            if(expected==null || PlayerState.currentTrack?.playlistOccurrenceId!=expected || q.entries.map{it.song.playlistOccurrenceId}!=queue.songs.map{it.playlistOccurrenceId})null
            else Sample(i,PlayerState.player.duration.value,PlayerState.player.currentPlaybackPositionMs(),!PlayerState.player.isPlaying.value)
        }
        if(s==null){if(tracking || ++ticks>200)close();return}
        if(s.duration<=0 || s.position<0){check(tracking || System.nanoTime()-created<25_000_000_000L);return}
        if(!tracking && s.index!=index)return
        if(s.index!=index){event("select $generation ${s.index}");index=s.index;opened=false}
        if(!opened){event("open $generation ${s.duration}");opened=true}
        if(!tracking && duration>0){
            // Check on the EDT again before touching the transport: a sampled pause is not a command.
            val result=ui {
                check(PlayerState.currentTrack?.playlistOccurrenceId==queue.songs[index].playlistOccurrenceId)
                when(offlineRestoreAction(restoreIntent,PlayerState.explicitPlaybackGeneration,seekIssued,
                    PlayerState.player.currentPlaybackPositionMs(),position,!PlayerState.player.isPlaying.value,paused)){
                    OfflineRestoreAction.FOLLOW_LIVE -> true
                    OfflineRestoreAction.WAIT -> {check(++ticks<200);false}
                    OfflineRestoreAction.SEEK -> {PlayerState.seekToPosition(position);restoreIntent=PlayerState.explicitPlaybackGeneration;seekIssued=true;false}
                    OfflineRestoreAction.PAUSE -> {PlayerState.pause();restoreIntent=PlayerState.explicitPlaybackGeneration;false}
                    OfflineRestoreAction.PLAY -> {PlayerState.play();restoreIntent=PlayerState.explicitPlaybackGeneration;false}
                }
            }
            if(!result)return
            // The observation above may precede the user action. Persist only a fresh next poll.
            tracking=true
            return
        }
        tracking=true;event("sample $generation ${s.position.coerceAtMost(s.duration)} ${if(s.paused)1 else 0}")
    }
    override fun close(){
        if(closed)return;closed=true;actor.shutdown()
        // EOF flushes the last confirmed observation. An unresponsive process cannot hold this profile indefinitely.
        runCatching{proc.outputStream.close()}
        watchdog.schedule({if(proc.isAlive)proc.destroyForcibly()},2,TimeUnit.SECONDS);watchdog.shutdown()
    }
}
