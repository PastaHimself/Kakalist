package com.metrolist.android.perf

import android.content.Intent
import android.os.Build
import androidx.core.content.FileProvider
import androidx.test.platform.app.InstrumentationRegistry
import com.metrolist.android.App
import com.metrolist.android.BuildConfig
import com.metrolist.android.playback.RustOfflineCopies
import com.metrolist.shared.playlistimport.RustOfflineSessionNative
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assume.assumeTrue
import org.junit.Test

/** Seed only the synthetic playlist; the timed interaction is driven externally on the installed app. */
class SavedLibraryPerfFixture {
    @Test
    fun seedFortyEightTrackSet() {
        assumeTrue(InstrumentationRegistry.getArguments().getString("syntheticPerf") == "1")
        check(BuildConfig.DEBUG && BuildConfig.RUST_QUEUE_JNI)
        check(Build.HARDWARE.contains("ranchu") || Build.HARDWARE.contains("goldfish"))
        val inst = InstrumentationRegistry.getInstrumentation()
        val target = inst.targetContext
        val launch = requireNotNull(target.packageManager.getLaunchIntentForPackage(target.packageName))
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        val activity = inst.startActivitySync(launch)
        try {
            val app = target.applicationContext as App
            runBlocking { withTimeout(45_000) { app.startup.await() } }
            inst.runOnMainSync {
                check(!app.recovery.isRecovering && app.infrastructureReady)
                if (!app.onboardingManager.isComplete) app.completeOnboarding(sendCrashReports = false)
            }
            val root = RustOfflineCopies.root(target)
            val page = requireNotNull(RustOfflineSessionNative.saved(root))
            check(!page.more && page.cards.none { it.count == 48 }) {
                "Run once per disposable profile; refusing an ambiguous fixture."
            }
            val folder = File(target.cacheDir, "images").apply { mkdirs() }
            val wav = File.createTempFile("perf-sample-", ".wav", folder)
            try {
                // Short valid mono PCM WAV: the benchmark scrolls metadata and never starts playback.
                val samples = 80
                val pcm = ByteBuffer.allocate(44 + samples * 2).order(ByteOrder.LITTLE_ENDIAN)
                fun tag(s: String) { pcm.put(s.toByteArray(Charsets.US_ASCII)) }
                tag("RIFF"); pcm.putInt(36 + samples * 2); tag("WAVE"); tag("fmt "); pcm.putInt(16)
                pcm.putShort(1); pcm.putShort(1); pcm.putInt(8000); pcm.putInt(16000)
                pcm.putShort(2); pcm.putShort(16); tag("data"); pcm.putInt(samples * 2)
                repeat(samples) { pcm.putShort(if (it % 2 == 0) 500 else -500) }
                wav.writeBytes(pcm.array())
                val uri = FileProvider.getUriForFile(target, target.packageName + ".fileprovider", wav)
                val manifest = RustOfflineCopies.import(target, List(48) { uri })
                val id = requireNotNull(RustOfflineSessionNative.open(root, manifest)).use { it.snapshot }
                val rows = requireNotNull(RustOfflineSessionNative.rows(root, id))
                assertEquals((0 until 48).toList(), rows.map { it.occurrence })
                check(rows.all { it.ready })
            } finally {
                wav.delete()
            }
        } finally {
            inst.runOnMainSync { activity.finish() }
        }
    }
}
