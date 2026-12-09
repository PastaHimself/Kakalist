package com.metrolist.desktop.ui.screens

import com.metrolist.desktop.state.playback.LyricsState
import com.metrolist.desktop.di.composeStateModule
import com.metrolist.desktop.state.playback.PlayerState
import com.metrolist.shared.settings.Settings
import com.metrolist.shared.state.coreModule
import com.metrolist.shared.youtube.di.sharedModule
import com.russhwolf.settings.PropertiesSettings
import java.net.NetworkInterface
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.attribute.PosixFilePermissions
import java.util.Properties
import java.util.concurrent.FutureTask
import javax.swing.SwingUtilities
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.koin.core.context.startKoin
import org.koin.core.context.stopKoin

/** Requires a NEW JVM, private HOME/XDG, kernel network namespace, Xvfb and a private ALSA sink. */
class OfflineDeckPlayerSessionTest {
    private fun <T> edt(fn:()->T):T {val task=FutureTask(fn);SwingUtilities.invokeAndWait(task);return task.get()}
    private fun await(label:String, test:()->Boolean) {val end=System.nanoTime()+25_000_000_000L;while(!edt(test)){if(System.nanoTime()>end)error("Timeout: $label");Thread.sleep(50)}}
    private fun tone(p:Path){
        val n=8000*15;val b=ByteBuffer.allocate(44+2*n).order(ByteOrder.LITTLE_ENDIAN)
        fun t(s:String){b.put(s.toByteArray(Charsets.US_ASCII))};t("RIFF");b.putInt(b.capacity()-8);t("WAVEfmt ");b.putInt(16);b.putShort(1);b.putShort(1);b.putInt(8000);b.putInt(16000);b.putShort(2);b.putShort(16);t("data");b.putInt(2*n)
        repeat(n){b.putShort((if(it%40<20)5000 else -5000).toShort())};Files.write(p,b.array())
    }
    @Test fun normalDispatchUsesRealPlayerQueueAndVirtualSoundDevice(){
        assumeTrue(System.getenv("KAKALIST_TEST_PRIVATE_SESSION")=="1")
        check(NetworkInterface.getNetworkInterfaces().toList().all{it.isLoopback}){"refusing non-isolated networking"}
        val root=Path.of(requireNotNull(System.getenv("KAKALIST_TEST_SESSION_ROOT"))).toRealPath()
        for(k in listOf("HOME","XDG_CONFIG_HOME","XDG_DATA_HOME","XDG_CACHE_HOME","XDG_RUNTIME_DIR"))check(Path.of(requireNotNull(System.getenv(k))).toRealPath().startsWith(root))
        check(Path.of(System.getProperty("user.home")).toRealPath().startsWith(root))
        check(System.getenv("PULSE_SERVER").startsWith("unix:$root/"));check(!java.awt.GraphicsEnvironment.isHeadless())
        val restore=System.getenv("KAKALIST_TEST_SESSION_PASS")=="restore"
        val profile=if(restore)root.resolve("snapshots") else Files.createDirectory(root.resolve("snapshots"),PosixFilePermissions.asFileAttribute(PosixFilePermissions.fromString("rwx------")))
        val media=root.resolve("audio");if(!restore){Files.createDirectory(media);tone(media.resolve("a.wav"));tone(media.resolve("b.wav"))}
        val source=media.resolve("sample.m3u");if(!restore)Files.writeString(source,"#EXTM3U\n#EXTINF:15,One\na.wav\n#EXTINF:15,Two\nb.wav\n#EXTINF:15,Again\na.wav\n")
        Settings.replaceSharedForTest(Settings(PropertiesSettings(Properties())))
        startKoin{modules(coreModule,sharedModule,composeStateModule)}
        val deck=OfflineDeck(CatalogEngine(requireNotNull(System.getenv("KAKALIST_TEST_DECK_BIN")),profile.toString()))
        val timed = Files.writeString(media.resolve("chosen.lrc"),"[00:00.00]Fixture intro\n[00:03.50]Second fixture line\n")
        val ui=edt{OfflineDeckWindow(null,deck,{source},chooseLyrics={timed}).also{it.show()}}
        try{
            // Same default callback as the Library button. Never substitute the playback or audio renderer.
            PlayerState.player.setExternalReportingEnabled(false)
            edt{PlayerState.setVolumeLevel(0.8f)}
            if(restore){
                check(!Files.exists(source))
                await("saved library"){ui.status.text=="1 saved playlists"}
                check(PlayerState.currentTrack==null);edt{ui.resumeSaved.doClick()}
                await("restored duplicate"){PlayerState.currentTrack?.title=="Again" && PlayerState.queue.state.value.currentIndex==2}
                await("restored exact paused position"){!PlayerState.player.isPlaying.value && PlayerState.player.currentPlaybackPositionMs() in 3600L..4400L}
                Thread.sleep(450)
                assertTrue(PlayerState.player.currentPlaybackPositionMs() in 3600L..4400L)
                edt{PlayerState.play()};await("audible restored playback"){PlayerState.player.isPlaying.value && PlayerState.player.currentPlaybackPositionMs()>4600}
                println("KAKALIST_PLAYER_SESSION_OK: separate original-player JVM restored third occurrence and confirmed paused position; resumed real output")
                return
            }
            await("library ready"){ui.status.text=="0 saved playlists"};edt{ui.importButton.doClick()};await("snapshot"){ui.choices.model.size==1}
            edt{ui.choices.selectedIndex=0;ui.open.doClick()};await("three occurrences"){ui.tracks.model.size==3}
            edt{ui.rememberPlayback.doClick();ui.tracks.selectedIndex=2;ui.start.doClick()}
            await("normal desktop dispatch"){PlayerState.currentTrack?.title=="Again"}
            await("audible media clock"){PlayerState.player.isPlaying.value && PlayerState.player.currentPosition.value>1900}
            edt{ui.attachLyrics.doClick()};await("explicit local LRC imported"){LyricsState.currentLyricsProvider=="Local LRC"}
            assertEquals(listOf(0L,3500L),LyricsState.currentLyricsEntries.map{it.time})
            val q=PlayerState.queue.state.value
            assertEquals(2,q.currentIndex);assertEquals(listOf("One","Two","Again"),q.entries.map{it.song.title})
            assertEquals(q.entries[0].song.id,q.entries[2].song.id);assertNotEquals(q.entries[0].key,q.entries[2].key)
            edt{PlayerState.pause()};await("pause"){!PlayerState.player.isPlaying.value}
            edt{PlayerState.seekToPosition(4000)};await("seek"){PlayerState.player.currentPlaybackPositionMs() in 3500..5000}
            edt { if(!com.metrolist.desktop.state.app.UiState.showLyricsDrawer)LyricsState.toggleLyricsDrawer() }
            assertTrue(com.metrolist.desktop.state.app.UiState.showLyricsDrawer)
            val entries=LyricsState.currentLyricsEntries
            val displayed=com.metrolist.shared.api.lyrics.LyricsUtils.findCurrentLineIndex(entries,PlayerState.player.currentPlaybackPositionMs())
            assertEquals("Second fixture line",entries[displayed].text)
            edt{PlayerState.play()};await("resume"){PlayerState.player.isPlaying.value && PlayerState.player.currentPlaybackPositionMs()>4100}
            edt{PlayerState.pause();PlayerState.seekToPosition(4000)}
            await("observed Rust checkpoint"){val path=profile.resolve("player-session-v1");runCatching{val b=ByteBuffer.wrap(Files.readAllBytes(path));b.getLong(112) in 3600L..4400L && b.get(128).toInt()==1}.getOrDefault(false)}
            Files.delete(source)
            println("KAKALIST_PLAYER_SESSION_OK: default dispatch, occurrence 3 of 3, play/pause/seek, durable checkpoint for second JVM")
        }finally{edt{ui.window.dispose();PlayerState.stop()};PlayerState.player.release();stopKoin();Settings.replaceSharedForTest(null)}
    }
}
