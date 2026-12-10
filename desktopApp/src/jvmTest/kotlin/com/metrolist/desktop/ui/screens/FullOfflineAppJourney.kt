package com.metrolist.desktop.ui.screens

import com.metrolist.desktop.state.playback.PlayerState
import com.metrolist.shared.settings.Settings
import java.awt.Component
import java.awt.Container
import java.awt.Window
import java.nio.file.*
import java.net.NetworkInterface
import java.util.concurrent.FutureTask
import javax.swing.*
import kotlin.system.exitProcess

/** Actual original desktop main/startup, original Library route, real chooser/player, kernel-isolated generated audio.
 * Not a production entry point. Two separate JVM processes are driven by smoke_desktop_session.sh. */
object FullOfflineAppJourney {
    private fun <T> edt(f:()->T):T{val task=FutureTask(f);SwingUtilities.invokeAndWait(task);return task.get()}
    private fun await(label:String, f:()->Boolean){val end=System.nanoTime()+75_000_000_000L;while(!edt(f)){check(System.nanoTime()<end){"Timeout: $label; windows="+edt{Window.getWindows().filter{it.isShowing}.map{it.name}}};Thread.sleep(80)};println("KAKALIST_APP_STEP_OK: "+label)}
    private fun all(c:Component):List<Component> = listOf(c)+if(c is Container)c.components.flatMap(::all) else emptyList()
    @JvmStatic fun main(args:Array<String>){
        val root=Path.of(requireNotNull(System.getenv("KAKALIST_TEST_SESSION_ROOT"))).toRealPath()
        check(System.getenv("KAKALIST_TEST_PRIVATE_SESSION")=="1" && NetworkInterface.getNetworkInterfaces().toList().all{it.isLoopback})
        for(k in listOf("HOME","XDG_CACHE_HOME","XDG_DATA_HOME","XDG_CONFIG_HOME","XDG_RUNTIME_DIR","KAKALIST_RUST_CATALOG_DIR"))check(Path.of(requireNotNull(System.getenv(k))).toRealPath().startsWith(root))
        val restore=System.getenv("KAKALIST_TEST_SESSION_PASS")=="restore"
        val src=root.resolve("fullfixture/queue.m3u");val cursor=root.resolve("fullprofile/player-session-v1")
        // This dev fixture exercises an existing desktop profile after onboarding; no user account or device.
        Settings.shared.desktopOnboardingInitialized=true;Settings.shared.desktopOnboardingComplete=true
        Settings.shared.minimizeToTrayOnClose=false
        Thread({
            try{
                fun dialog()=Window.getWindows().filterIsInstance<JDialog>().firstOrNull{it.isShowing && it.title=="Local playlists"}
                await("actual main composed Library and displayed its dialog"){dialog()!=null}
                fun controls()=all(requireNotNull(dialog()))
                fun button(label:String)=controls().filterIsInstance<JButton>().first{it.text==label}
                fun lists()=controls().filterIsInstance<JList<*>>()
                edt{PlayerState.player.setExternalReportingEnabled(false);PlayerState.setVolumeLevel(0.8f)}
                if(!restore){
                    // File picker opens modally; doClick must return via Swing's nested event loop.
                    SwingUtilities.invokeLater{button("Import M3U").doClick()}
                    fun chooser()=Window.getWindows().filter{it.isShowing}.flatMap{all(it)}.filterIsInstance<JFileChooser>().firstOrNull()
                    await("real file picker"){chooser()!=null};edt{chooser()!!.apply{selectedFile=src.toFile();approveSelection()}}
                    await("import in original Library"){lists().first().model.size==1}
                    edt{lists().first().selectedIndex=0;button("Open playlist").doClick()}
                    await("three tracks"){lists().last().model.size==3}
                    edt{controls().filterIsInstance<JCheckBox>().first{it.text.startsWith("Save listening")}.doClick();lists().last().selectedIndex=2;button("Play selected track").doClick()}
                    await("third audible occurrence"){PlayerState.queue.state.value.currentIndex==2 && PlayerState.player.isPlaying.value && PlayerState.player.currentPlaybackPositionMs()>900}
                    edt{PlayerState.pause()};await("paused"){!PlayerState.player.isPlaying.value};edt{PlayerState.seekToPosition(4000)}
                    await("real output checkpoint"){runCatching{val b=java.nio.ByteBuffer.wrap(Files.readAllBytes(cursor));b.getInt(108)==2 && b.getLong(112) in 3600L..4400L && b.get(128).toInt()==1}.getOrDefault(false)}
                    Files.delete(src)
                }else{
                    check(!Files.exists(src))
                    await("saved snapshot listed after application relaunch"){lists().first().model.size==1}
                    edt{check(!PlayerState.player.isPlaying.value);lists().first().selectedIndex=0;button("Archive selected").doClick()}
                    await("archived snapshot removed from active list"){lists().first().model.size==0 && controls().filterIsInstance<JLabel>().any{it.text=="0 saved playlists"}}
                    edt{button("Resume saved").doClick()}
                    await("refuse resume of archived snapshot"){controls().filterIsInstance<JLabel>().any{it.text.orEmpty().startsWith("Saved session unavailable")}}
                    edt{check(!PlayerState.player.isPlaying.value);controls().filterIsInstance<JToggleButton>().first{it.text=="Archived playlists"}.doClick()}
                    await("archived list"){lists().first().model.size==1 && controls().filterIsInstance<JButton>().any{it.text=="Restore selected"}}
                    edt{lists().first().selectedIndex=0;button("Restore selected").doClick()}
                    await("restored snapshot removed from archive view"){lists().first().model.size==0 && controls().filterIsInstance<JLabel>().any{it.text=="0 archived playlists"}}
                    edt{check(!PlayerState.player.isPlaying.value);button("Resume saved").doClick()}
                    await("exact duplicate and still-paused original output"){PlayerState.currentTrack?.title=="Again" && PlayerState.queue.state.value.currentIndex==2 && !PlayerState.player.isPlaying.value && PlayerState.player.currentPlaybackPositionMs() in 3600L..4400L}
                    edt{PlayerState.play()};await("restored audible output"){PlayerState.player.isPlaying.value && PlayerState.player.currentPlaybackPositionMs()>5500}
                }
                edt{dialog()!!.dispose();PlayerState.stop()};println("KAKALIST_FULL_APP_OK: "+if(restore)"restore" else "save")
                // Exercise original application shutdown, not test JVM hard-exit.
                ProcessHandle.current().let { ProcessBuilder("kill","-TERM",it.pid().toString()).start().waitFor() }
            }catch(t:Throwable){println("KAKALIST_APP_DIAGNOSTIC: "+edt{listOf("queueIndex="+PlayerState.queue.state.value.currentIndex,"position="+PlayerState.player.currentPlaybackPositionMs(),"duration="+PlayerState.player.duration.value,"playing="+PlayerState.player.isPlaying.value,"generation="+PlayerState.explicitPlaybackGeneration)})
                println("KAKALIST_APP_FIXTURE_FAILED: "+t.stackTraceToString());exitProcess(2)}
        },"fixture-ui-driver").apply{isDaemon=true;start()}
        com.metrolist.desktop.main(arrayOf("--local-playlists"))
    }
}
