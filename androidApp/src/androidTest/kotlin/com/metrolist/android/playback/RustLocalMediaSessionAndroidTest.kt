package com.metrolist.android.playback

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.net.Uri
import android.os.IBinder
import android.os.SystemClock
import androidx.media3.common.Player
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import androidx.test.platform.app.InstrumentationRegistry
import com.metrolist.android.App
import com.metrolist.android.BuildConfig
import com.metrolist.shared.model.SongItem
import com.metrolist.shared.playlistimport.RustOfflineSessionNative
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.CountDownLatch
import java.util.concurrent.FutureTask
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

/** Exercises the installed debug MusicService and Media3 controller, not a local Player fake. */
class RustLocalMediaSessionAndroidTest {
    private val inst
        get() = InstrumentationRegistry.getInstrumentation()

    private fun <T> main(fn: () -> T): T {
        val t = FutureTask<T> { fn() }
        inst.runOnMainSync(t)
        return t.get()
    }

    private fun until(label: String, diagnostics: () -> String = { "" }, test: () -> Boolean) {
        val end = SystemClock.elapsedRealtime() + 12_000
        while (!main(test)) {
            if (SystemClock.elapsedRealtime() > end) fail("Timed out: " + label + main(diagnostics))
            SystemClock.sleep(50)
        }
    }

    /** Perform actions through the real accessibility tree; never dispatch to the product click handler from the test. */
    private fun clickAppLabel(label: String) = awaitAppLabel(label, click = true)

    private fun awaitAppLabel(label: String, click: Boolean = false) {
        val automation=inst.uiAutomation
        val pkg=inst.targetContext.packageName
        val end=SystemClock.elapsedRealtime()+20_000
        fun find(node:android.view.accessibility.AccessibilityNodeInfo):android.view.accessibility.AccessibilityNodeInfo? {
            if(node.packageName?.toString()!=pkg)return null
            if(node.text?.toString()==label||node.contentDescription?.toString()==label)return node
            for(i in 0 until node.childCount){val child=node.getChild(i)?:continue;val matched=find(child);if(matched!=null)return matched}
            return null
        }
        while(SystemClock.elapsedRealtime()<end){
            val root=automation.rootInActiveWindow
            var node=root?.let(::find)
            if (!click && node?.isVisibleToUser == true) return
            while(click && node!=null){
                if(node.isEnabled&&node.isClickable&&node.performAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_CLICK))return
                node=node.parent
            }
            SystemClock.sleep(100)
        }
        fail(if (click) "No enabled app control: $label" else "No visible app label: $label")
    }
    private fun tone(file: File, seconds: Int = 6) {
        val rate = 8000
        val samples = rate * seconds
        val body = samples * 2
        val b = ByteBuffer.allocate(44 + body).order(ByteOrder.LITTLE_ENDIAN)
        fun text(s: String) {
            b.put(s.toByteArray(Charsets.US_ASCII))
        }
        text("RIFF")
        b.putInt(36 + body)
        text("WAVE")
        text("fmt ")
        b.putInt(16)
        b.putShort(1)
        b.putShort(1)
        b.putInt(rate)
        b.putInt(2 * rate)
        b.putShort(2)
        b.putShort(16)
        text("data")
        b.putInt(body)
        repeat(samples) { b.putShort((if (it % 40 < 20) 1200 else -1200).toShort()) }
        file.writeBytes(b.array())
    }

    /** One main-thread observation. Diagnostics contain ordinals, not file or snapshot IDs. */
    private data class SourceState(
        val controllerState: Int,
        val serviceState: Int,
        val playWhenReady: Boolean,
        val controllerPlaying: Boolean,
        val servicePlaying: Boolean,
        val controllerMs: Long,
        val serviceMs: Long,
        val queueIndex: Int,
        val queueOccurrences: List<Int>,
        val currentOccurrence: Int,
    ) {
        fun readyPaused() = controllerState == Player.STATE_READY && serviceState == Player.STATE_READY &&
            !playWhenReady && !controllerPlaying && !servicePlaying

        fun assertSource(stage: String) {
            assertTrue("$stage: expected READY and paused on both sides: $this", readyPaused())
            assertEquals("$stage: queue index", 1, queueIndex)
            assertEquals("$stage: source order (-1 means unknown)", listOf(0, 1, 2), queueOccurrences)
            assertEquals("$stage: current occurrence", 1, currentOccurrence)
        }
    }

    /** Only the existing offline, emulator-only browse pass may call this. */
    private fun verifySavedTogether(
        svc: MusicService,
        controller: MediaController,
        source: String,
        sibling: String,
        expectedSong: String,
    ) {
        // All three source rows are A. Only the first occurrence has a Related button.
        val sourceOccurrences = List(3) { "native:$source:$it" }
        fun observe(): SourceState {
            val queue = svc.player.queueState.value
            return SourceState(
                controller.playbackState, svc.player.playbackState, controller.playWhenReady,
                controller.isPlaying, svc.player.isPlaying.value,
                controller.currentPosition, svc.player.getRealtimePositionMs(), queue.currentIndex,
                queue.entries.map { sourceOccurrences.indexOf(it.song.playlistOccurrenceId) },
                sourceOccurrences.indexOf(svc.player.currentSong.value?.playlistOccurrenceId),
            )
        }

        // Media3 masks pause locally before the session's clock update. Use the same
        // explicit paused seek as the save pass, not adjacent reads during that handoff.
        main { controller.pause() }
        val diagnostic = { "; actual: " + observe() }
        lateinit var paused: SourceState
        until("paused source before browsing", diagnostic) {
            paused = observe()
            paused.readyPaused()
        }
        paused.assertSource("Before seek")
        main { controller.seekTo(3000L) }
        until("READY and paused at 3000 ± 250 ms on both clocks", diagnostic) {
            paused = observe()
            paused.readyPaused() && paused.controllerMs in 2750L..3250L && paused.serviceMs in 2750L..3250L
        }
        paused.assertSource("Before browsing")

        fun assertUnchanged(stage: String) {
            val actual = main { observe() }
            actual.assertSource(stage)
            assertTrue("$stage: controller moved from ${paused.controllerMs} to ${actual.controllerMs} ms",
                kotlin.math.abs(actual.controllerMs - paused.controllerMs) < 300L)
            assertTrue("$stage: service moved from ${paused.serviceMs} to ${actual.serviceMs} ms",
                kotlin.math.abs(actual.serviceMs - paused.serviceMs) < 300L)
        }
        clickAppLabel("New playlist")
        clickAppLabel("Browse saved offline sets")
        clickAppLabel("Set ${source.take(10)} · 3 tracks")
        clickAppLabel("Related")
        val label = "Set ${sibling.take(10)} · track 4 · together in 1 set"
        awaitAppLabel(label)
        assertUnchanged("After browsing")

        // Simulate the synthetic target disappearing between display and selection.
        val copy = requireNotNull(RustOfflineCopies.local(inst.targetContext, expectedSong))
        val hidden = File(copy.parentFile, copy.name + ".held")
        check(!hidden.exists() && copy.renameTo(hidden))
        try {
            clickAppLabel(label)
            awaitAppLabel("A set changed or media is missing. Go back and try again.")
            assertUnchanged("After stale selection")
        } finally {
            check(hidden.renameTo(copy))
        }

        clickAppLabel("Back to tracks")
        clickAppLabel("Related")
        clickAppLabel(label)
        val targetOrder = List(4) { "native:$sibling:$it" }
        var sawOrder = false
        var sawTarget = false
        var sawDuration = false
        var sawPlaying = false
        val targetDiagnostic = {
            val p = svc.player
            val q = p.queueState.value
            val order = q.entries.map { targetOrder.indexOf(it.song.playlistOccurrenceId) }
            "; index=${q.currentIndex} order=$order occurrence=${targetOrder.indexOf(p.currentSong.value?.playlistOccurrenceId)}" +
                " song=${p.currentSong.value?.id == expectedSong} resource=${p.currentPlaybackResource.value?.videoId == expectedSong}" +
                " controller(state,intent,playing,duration,ms)=${controller.playbackState},${controller.playWhenReady}," +
                "${controller.isPlaying},${controller.duration},${controller.currentPosition}" +
                " service=${p.playbackState},${p.wantsPlayback},${p.isPlaying.value},${p.duration.value},${p.getRealtimePositionMs()}" +
                " seen(order,target,duration,playing)=$sawOrder,$sawTarget,$sawDuration,$sawPlaying"
        }
        until("saved sibling's fourth occurrence plays its nine-second PCM file", targetDiagnostic) {
            val queue = svc.player.queueState.value
            val song = svc.player.currentSong.value
            val ordered = queue.currentIndex == 3 && queue.entries.map { it.song.playlistOccurrenceId } == targetOrder
            val target = song?.playlistOccurrenceId == targetOrder[3] && song.id == expectedSong &&
                svc.player.currentPlaybackResource.value?.videoId == expectedSong
            val durationMatches = controller.duration in 8900L..9100L
            val playing = controller.playbackState == Player.STATE_READY && controller.isPlaying && controller.currentPosition > 300
            sawOrder = sawOrder || ordered
            sawTarget = sawTarget || target
            sawDuration = sawDuration || durationMatches
            sawPlaying = sawPlaying || playing
            ordered && target && durationMatches && playing
        }
        println("RUST_OFFLINE_MEDIA3_SAVED_TOGETHER_OK")
    }

    @Test
    fun serviceControllerCanPauseSeekAndResumeGeneratedFileAfterNativeQueueEdit() {
        assumeTrue(
            BuildConfig.RUST_QUEUE_JNI &&
                InstrumentationRegistry.getArguments().getString("syntheticPlayback") == "1"
        )
        check(
            android.os.Build.HARDWARE.contains("ranchu") ||
                android.os.Build.HARDWARE.contains("goldfish")
        ) {
            "Only a disposable emulator may run this fixture"
        }
        val context = inst.targetContext
        val fixture = File.createTempFile("kakalist-tone-", ".wav", context.cacheDir)
        var service: MusicService? = null
        var control: MediaController? = null
        var bound = false
        val latch = CountDownLatch(1)
        var nullBinding = false
        val conn =
            object : ServiceConnection {
                override fun onServiceConnected(name: ComponentName, binder: IBinder) {
                    service = (binder as MusicService.MusicBinder).getService()
                    latch.countDown()
                }

                override fun onNullBinding(name: ComponentName) { nullBinding = true; latch.countDown() }
                override fun onServiceDisconnected(name: ComponentName) {}
            }
        val launch =
            requireNotNull(context.packageManager.getLaunchIntentForPackage(context.packageName))
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        val pass=InstrumentationRegistry.getArguments().getString("sessionPass")
        if(pass=="browse")launch.action=com.metrolist.android.MainActivity.ACTION_LIBRARY
        val activity = inst.startActivitySync(launch)
        try {
            // Production deliberately stops MusicService if the asynchronous original App is not
            // initialized yet. Starting the Activity synchronously does not wait for database setup.
            val app = context.applicationContext as App
            check(!main { app.recovery.isRecovering }) { "Original application is in startup recovery" }
            runBlocking { withTimeout(45_000) { app.startup.await() } }
            assertTrue("Original App startup completed without playback infrastructure", main { app.infrastructureReady })
            // Fresh installs deliberately disable both playback services until onboarding finishes.
            // Use the same real completion method as the UI, declining crash reports. Never toggle
            // a PackageManager component directly and never do this on a user's device.
            main { if (!app.onboardingManager.isComplete) app.completeOnboarding(sendCrashReports = false) }
            assertTrue("Real app onboarding must permit local playback", main { app.onboardingManager.isComplete })
            tone(fixture)
            val component = ComponentName(context, MusicService::class.java)
            bound =
                context.bindService(
                    Intent().setComponent(component).putExtra("internal_bind", true),
                    conn,
                    Context.BIND_AUTO_CREATE,
                )
            assertTrue("Android rejected the explicit MusicService bind", bound)
            assertTrue("MusicService did not deliver its binder", latch.await(12, TimeUnit.SECONDS))
            assertFalse("MusicService returned a null binder after real application startup", nullBinding)
            val svc = requireNotNull(service)
            runBlocking { withTimeout(15_000) { svc.awaitPlaybackRestore() } }
            val future = main {
                MediaController.Builder(context, SessionToken(context, component)).buildAsync()
            }
            val c = future.get(15, TimeUnit.SECONDS)
            control = c
            if(pass=="browse"){
                main{svc.player.setExternalReportingEnabled(false)}
                val root=RustOfflineCopies.root(context)
                val prior=requireNotNull(com.metrolist.shared.playlistimport.RustOfflineSessionNative.saved(root)).cards.single()
                assertEquals(3,prior.count);assertFalse(main{c.isPlaying})
                val images = File(context.cacheDir, "images").apply { mkdirs() }
                val origin = File.createTempFile("shared-tone-", ".wav", images)
                val target = File.createTempFile("related-tone-", ".wav", images)
                val sibling: String
                val expectedSong: String
                try {
                    tone(origin)
                    tone(target, seconds = 9)
                    val digest = java.security.MessageDigest.getInstance("SHA-256").digest(target.readBytes())
                    expectedSong = RustOfflineCopies.PREFIX + digest.joinToString("") {
                        "%02x".format(java.util.Locale.ROOT, it)
                    }
                    fun uri(file: File) = androidx.core.content.FileProvider.getUriForFile(
                        context, context.packageName + ".fileprovider", file
                    )
                    val a = uri(origin)
                    val manifest = RustOfflineCopies.import(context, listOf(a, a, a, uri(target)))
                    sibling = requireNotNull(RustOfflineSessionNative.open(root, manifest, 0)).use { it.snapshot }
                } finally {
                    origin.delete()
                    target.delete()
                }
                assertEquals(2,requireNotNull(com.metrolist.shared.playlistimport.RustOfflineSessionNative.saved(root)).cards.size)
                clickAppLabel("New playlist");clickAppLabel("Browse saved offline sets");clickAppLabel("Set "+prior.id.take(10)+" · 3 tracks")
                assertFalse(main{c.isPlaying});clickAppLabel("Track 2 · same audio as track 1")
                until("real Library opened chosen older duplicate"){svc.player.queueState.value.currentIndex==1 &&
                    svc.player.currentSong.value?.playlistOccurrenceId=="native:"+prior.id+":1" && c.isPlaying && c.currentPosition>300}
                val refused=CountDownLatch(1);var wrong=true
                main{svc.rustOffline.launchSaved("f".repeat(64),0){ok->wrong=ok;refused.countDown()}}
                assertTrue(refused.await(5,TimeUnit.SECONDS));assertFalse(wrong)
                until("failed selection preserved actual playback"){svc.player.queueState.value.currentIndex==1 && c.isPlaying && c.currentPosition>550}
                verifySavedTogether(svc, c, prior.id, sibling, expectedSong)
                main{svc.rustOffline.close();c.stop()};until("Media3 stops"){!c.isPlaying}
                println("RUST_OFFLINE_MEDIA3_BROWSE_OK");return
            }
            if(pass=="save" || pass=="restore"){
                val root=RustOfflineCopies.root(context);val resume=pass=="restore";check(main{!c.isPlaying})
                val manifest=if(!resume){
                    check(!root.exists())
                    val origin=File(context.cacheDir,"images").apply{mkdirs()}.resolve("private-session-generated.wav")
                    try { tone(origin)
                        val uri=androidx.core.content.FileProvider.getUriForFile(context,context.packageName+".fileprovider",origin)
                        RustOfflineCopies.import(context,listOf(uri,uri,uri))
                    }finally{origin.delete()}
                }else null
                val ready=CountDownLatch(1);var accepted=false
                main {svc.player.setExternalReportingEnabled(false);svc.rustOffline.launch(manifest,2){ok->accepted=ok;ready.countDown()}}
                assertTrue("native session callback",ready.await(24,TimeUnit.SECONDS));assertTrue("native session accepted",accepted)
                until("third identical track retained"){svc.player.queueState.value.currentIndex==2 && c.duration in 5900L..6100L}
                if(!resume){
                    until("actual foreground audio advanced"){c.isPlaying && c.currentPosition>300}
                    main {c.pause()};until("paused"){!c.isPlaying};main {c.seekTo(3000)}
                    until("precise durable paused occurrence"){
                        runCatching{val b=ByteBuffer.wrap(File(root,"player-session-v1").readBytes());b.getInt(108)==2 && b.getLong(112) in 2750L..3250L && b.get(128).toInt()==1}.getOrDefault(false)
                    }
                }else{
                    until("explicit restored paused position"){!c.isPlaying && c.currentPosition in 2750L..3250L}
                    val a=main{c.currentPosition};SystemClock.sleep(300);assertTrue(kotlin.math.abs(main{c.currentPosition}-a)<120)
                    main{c.play()};until("restored service actually plays"){c.isPlaying && c.currentPosition>3650}
                }
                main{svc.rustOffline.close();c.stop()};until("Media3 stops"){!c.isPlaying}
                println("RUST_OFFLINE_MEDIA3_${pass.uppercase()}_OK")
                return
            }
            val song =
                SongItem(
                    "kakalist-generated-audio",
                    "Synthetic tone",
                    null,
                    emptyList(),
                    null,
                    duration = 6,
                    isLocal = true,
                )
            main {
                svc.player.setExternalReportingEnabled(false)
                svc.player.setQueue(
                    listOf(song, song, song.copy(id = "unplayed")),
                    1,
                    false,
                    0,
                    false,
                    false,
                )
                val active = svc.player.queueState.value.entries[1].key
                svc.player.moveQueueItem(1, 0, null)
                assertEquals(active, svc.player.queueState.value.entries[0].key)
                svc.player.play(song, Uri.fromFile(fixture).toString(), false)
            }
            until("real service decoded local WAV") {
                svc.player.playbackState == Player.STATE_READY &&
                    c.playbackState == Player.STATE_READY &&
                    c.duration in 5900L..6100L
            }
            main { c.play() }
            until("MediaController started PCM timeline") {
                c.isPlaying && svc.player.currentPosition.value > 200L
            }
            main { c.pause() }
            until("controller pause reached service") {
                !svc.player.isPlaying.value && !c.isPlaying
            }
            val paused = main { c.currentPosition }
            SystemClock.sleep(250)
            assertTrue(kotlin.math.abs(main { c.currentPosition } - paused) < 120)
            main { c.seekTo(3000) }
            until("paused client and service seek") {
                !c.isPlaying &&
                    c.currentPosition in 2750L..3350L &&
                    svc.player.currentPosition.value in 2750L..3350L
            }
            main { c.play() }
            until("resumed past seek") { c.isPlaying && svc.player.currentPosition.value > 3270L }
            main { c.stop() }
            until("stop reset local player") {
                svc.player.playbackState == Player.STATE_IDLE && !c.isPlaying
            }
        } finally {
            try {
                main {
                    control?.release()
                    service?.player?.stop()
                }
            } finally {
                if (bound) context.unbindService(conn)
                main { activity.finish() }
                fixture.delete()
            }
        }
    }
}
