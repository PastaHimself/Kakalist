@file:OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)

package com.metrolist.android.perf

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.os.Build
import android.os.Bundle
import android.os.Looper
import android.os.SystemClock
import android.util.Base64
import android.view.View
import android.view.ViewGroup
import androidx.compose.ui.node.RootForTest
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.test.platform.app.InstrumentationRegistry
import com.metrolist.android.App
import com.metrolist.android.BuildConfig
import com.metrolist.android.MainActivity
import com.metrolist.android.locale.AppLocale
import com.metrolist.shared.auth.AuthManager
import com.metrolist.shared.generated.resources.Res
import com.metrolist.shared.generated.resources.loading
import com.metrolist.shared.model.HomeSection
import com.metrolist.shared.model.SongItem
import com.metrolist.shared.settings.Settings
import com.metrolist.shared.viewmodels.HomeViewModel.HomeUiState
import com.metrolist.shared.youtube.playback.PlaybackNetworkStateStore
import com.russhwolf.settings.Settings as KmpSettings
import com.russhwolf.settings.SharedPreferencesSettings
import java.security.MessageDigest
import java.util.concurrent.CountDownLatch
import java.util.concurrent.FutureTask
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.Json
import org.jetbrains.compose.resources.getString
import org.junit.Assume.assumeTrue
import org.junit.Test

/** Only the disposable API 35 fixture. The app contains no timer or loading gate. */
class LateHomeControl {
    private val inst = InstrumentationRegistry.getInstrumentation()
    private val app get() = inst.targetContext.applicationContext as App

    private class Gate(val raw: KmpSettings, private val expected: String) : KmpSettings by raw {
        val count = AtomicInteger()
        val entered = AtomicLong()
        val returned = AtomicLong()
        val open = CountDownLatch(1)
        @Volatile var armed = false
        @Volatile var intact = false
        override fun getString(key: String, defaultValue: String): String {
            if (!armed || key != "lastHomePageJson") return raw.getString(key, defaultValue)
            check(Looper.myLooper() !== Looper.getMainLooper())
            check(count.incrementAndGet() == 1)
            entered.set(System.nanoTime())
            check(open.await(32, TimeUnit.SECONDS))
            val value = raw.getString(key, defaultValue)
            intact = value.isNotEmpty() && value == expected
            returned.set(System.nanoTime())
            return value
        }
    }

    private fun <T> ui(block: () -> T): T {
        val future = FutureTask<T> { block() }
        inst.runOnMainSync(future)
        return future.get(2, TimeUnit.SECONDS)
    }

    private fun await(limitMs: Long, status: String, ok: () -> Boolean) {
        val until = SystemClock.elapsedRealtime() + limitMs
        while (!ok()) {
            check(SystemClock.elapsedRealtime() < until) { status }
            SystemClock.sleep(70) // instrumentation thread only, never main
        }
    }

    // Fixed methods on the pinned, unminified debug probe. No activity/identity output.
    private val timing get() = Class.forName("com.metrolist.android.perf.HomeTiming")
    private fun current(): Any? =
        timing.getDeclaredField("current").apply { isAccessible = true }.get(null)
    private fun Any.read(name: String): Any? =
        javaClass.getDeclaredMethod(name).apply { isAccessible = true }.invoke(this)
    private fun Any.populated(): Long = checkNotNull(read("getWindow")).read("getPopulated") as Long
    private fun Any.origin(): Long = javaClass.getDeclaredField("origin").apply { isAccessible = true }.getLong(this)
    private fun Any.result(): String? = read("getResult") as? String

    private fun offline() {
        check(android.provider.Settings.Global.getInt(app.contentResolver, "airplane_mode_on") == 1)
        check(requireNotNull(app.getSystemService(ConnectivityManager::class.java)).activeNetwork == null)
    }

    private fun testSettings(size: Int): Pair<Gate, Settings> {
        val codec = Json { classDiscriminator = "_type" }
        val original = codec.decodeFromString(HomeUiState.serializer(), Settings.shared.lastHomePageJson)
        check(original.sections.size == 8 && original.chips.size == 24 && original.sessionKey != null)
        check(original.sections.flatMap { it.items }.map { it.id } ==
            List(96) { "perf-home-" + (it + 1).toString().padStart(3, '0') })
        val rows = if (size == 96) 12 else 24
        fun song(i: Int): SongItem {
            val n = (i + 1).toString().padStart(3, '0')
            return SongItem("perf-home-$n", "Bench track $n", null, emptyList(), null,
                duration = 120L, musicVideoType = "MUSIC_VIDEO_TYPE_ATV", isLocal = true)
        }
        val sections = List(8) { i ->
            HomeSection("Bench shelf ${i+1}", List(rows) { song(rows*i+it) }, isListStyle = true)
        }
        fun group(i: Int) = if (size == 288) List(24) { song(i + it) } else emptyList()
        val seed = HomeUiState(data = sections, sections = sections, chips = original.chips,
            sessionKey = original.sessionKey, contentLocaleSignature = original.contentLocaleSignature,
            keepListening = group(192), quickPicks = group(216), trending = group(240), forgottenFavorites = group(264))
        check(seed.loadedHomeSongs().size == size)
        val store = app.getSharedPreferences("synthetic_late_control", Context.MODE_PRIVATE)
        check(store.all.isEmpty())
        // The real app reapplies the system region before the VM reads the cache.
        // Blank resolved fields would make it correctly invalidate this synthetic blob.
        val source = Settings.shared
        val country = source.lastResolvedContentCountry
        val language = source.lastResolvedContentLanguage
        check(country.isNotBlank() && original.contentLocaleSignature?.substringAfterLast(':') == country)
        check(language.isNotBlank() && language == AppLocale.systemLocale(app).toLanguageTag())
        val expected = codec.encodeToString(HomeUiState.serializer(), seed)
        val gate = Gate(SharedPreferencesSettings(store), expected)
        val test = Settings(gate)
        test.defaultOpenTab = "HOME"
        check(source.contentCountry == test.contentCountry && source.contentLanguage == test.contentLanguage)
        test.lastResolvedContentCountry = country
        test.lastResolvedContentLanguage = language
        test.lastHomePageJson = expected
        check(codec.decodeFromString(HomeUiState.serializer(), test.lastHomePageJson) == seed)
        return gate to test
    }

    private data class Ui(val skeleton: Boolean, val tracks: List<String>)

    private fun snapshot(decor: View, loading: String): Ui {
        var skeleton = false
        val tracks = mutableListOf<String>()
        fun walk(n: SemanticsNode) {
            if (!n.layoutInfo.isPlaced || !n.layoutInfo.isAttached || n.layoutInfo.isDeactivated) return
            val r = n.boundsInRoot
            if (r.width > 0 && r.height > 0 && r.left < decor.width && r.top < decor.height && r.right > 0 && r.bottom > 0) {
                if (loading in n.config.getOrNull(SemanticsProperties.ContentDescription).orEmpty()) skeleton = true
                n.config.getOrNull(SemanticsProperties.Text).orEmpty().forEach {
                    if (it.text.matches(Regex("Bench track [0-9]{3}"))) tracks += "${it.text}@${r}"
                }
            }
            n.children.forEach(::walk)
        }
        fun visit(v: View) {
            if (v is RootForTest) walk(v.semanticsOwner.rootSemanticsNode)
            else if (v is ViewGroup) repeat(v.childCount) { visit(v.getChildAt(it)) }
        }
        visit(decor)
        return Ui(skeleton, tracks)
    }

    @Test
    fun isolated() {
        val args = InstrumentationRegistry.getArguments()
        assumeTrue(args.getString("syntheticLateHome") == "1")
        check(BuildConfig.DEBUG && Build.VERSION.SDK_INT == 35 && app.packageName == "com.metrolist.music.debug")
        check(Build.HARDWARE.contains("ranchu") || Build.HARDWARE.contains("goldfish"))
        check(Looper.myLooper() !== Looper.getMainLooper())
        val mode = requireNotNull(args.getString("mode"))
        val size = requireNotNull(args.getString("tracks")).toInt()
        check(mode in setOf("immediate", "late", "timeout", "recreate") && size in setOf(96, 288))
        offline()
        val loading = runBlocking {
            withTimeout(30_000) { app.startup.await() }
            getString(Res.string.loading)
        }
        check(!AuthManager().isLoggedIn && app.onboardingManager.isComplete && app.infrastructureReady)
        check(Settings.sharedOverrideForTest() == null && ui { current() == null })
        val (gate, temporary) = testSettings(size)
        var activity: Activity? = null
        try {
            ui {
                Settings.replaceSharedForTest(temporary)
                gate.armed = true
            }
            val launch = Intent(app, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            val owner = inst.startActivitySync(launch)
            activity = owner
            val decor = ui { owner.window.decorView }
            await(10_000, "No visible gated Home skeleton") {
                gate.entered.get() > 0 && ui {
                    val capture = current() ?: return@ui false
                    val visible = snapshot(decor, loading)
                    decor.isAttachedToWindow && decor.isHardwareAccelerated && visible.skeleton &&
                        visible.tracks.isEmpty() && capture.populated() < 0
                }
            }
            val capture = ui { checkNotNull(current()) }
            val origin = ui { capture.origin() }
            val committed = CountDownLatch(1)
            val paint = AtomicLong()
            ui {
                decor.viewTreeObserver.registerFrameCommitCallback {
                    paint.set(System.nanoTime())
                    committed.countDown()
                }
            }
            check(committed.await(4, TimeUnit.SECONDS)) { "No natural hardware commit" }
            check(ui { snapshot(decor, loading).let { it.skeleton && it.tracks.isEmpty() } && capture.populated() < 0 })
            check(gate.count.get() == 1 && gate.entered.get() <= paint.get() && gate.returned.get() == 0L)
            check(!PlaybackNetworkStateStore.current.connected)
            var released = 0L
            var digest = "-"
            var report = ""
            if (mode == "recreate") {
                val probeThread = capture.javaClass.getDeclaredField("thread").apply { isAccessible = true }.get(capture) as Thread
                check(probeThread.isAlive)
                val monitor = inst.addMonitor(MainActivity::class.java.name, null, false)
                try {
                    ui { owner.recreate() }
                    val replacement = checkNotNull(inst.waitForMonitorWithTimeout(monitor, 8_000))
                    check(replacement !== owner)
                    activity = replacement
                    await(4_000, "Probe still attached") {
                        ui {
                            owner.isDestroyed && current() == null && capture.result() == null &&
                                Class.forName("com.metrolist.shared.perf.MeasureKt")
                                    .getDeclaredMethod("getHomeObserver").invoke(null) == null
                        } && !probeThread.isAlive
                    }
                } finally { inst.removeMonitor(monitor) }
            } else {
                if (mode != "timeout") {
                    if (mode == "late") {
                        val left = paint.get() + 5_500_000_000L - System.nanoTime()
                        if (left > 0) TimeUnit.NANOSECONDS.sleep(left)
                        check(System.nanoTime() - paint.get() >= 5_500_000_000L)
                    }
                    check(ui { current() === capture && capture.populated() < 0 && capture.result() == null })
                    released = System.nanoTime()
                    gate.open.countDown()
                    await(9_000, "No observed shelf") {
                        check(gate.returned.get() == 0L || gate.intact) { "Cache read mismatch" }
                        ui { capture.populated() >= 0 }
                    }
                    val shelf = ui { capture.populated() }
                    check(gate.returned.get() in released..(origin + shelf))
                    check(gate.intact) { "Cache read mismatch" }
                    // Sample after entry transitions without delaying publication or requesting draws.
                    val settle = origin + shelf + 1_000_000_000L - System.nanoTime()
                    if (settle > 0) TimeUnit.NANOSECONDS.sleep(settle)
                    var rows = Ui(true, emptyList())
                    await(700, "No visible synthetic content") {
                        rows = ui {
                            val sample = snapshot(decor, loading)
                            check(current() === capture && capture.result() == null)
                            check(System.nanoTime() - origin < shelf + 2_000_000_000L)
                            sample
                        }
                        !rows.skeleton && rows.tracks.isNotEmpty()
                    }
                    digest = MessageDigest.getInstance("SHA-256").digest(rows.tracks.sorted().joinToString().toByteArray())
                        .joinToString("") { "%02x".format(it) }
                }
                await(22_000, "No bounded report") { ui { capture.result() != null } }
                report = ui { checkNotNull(capture.result()) }
                check(report.startsWith("Kakalist #8 probe v3, API 35"))
                check("initial loading/restoring/error/content=true/true/false/false" in report)
                if (mode == "timeout") {
                    check("shelf=na end=20000" in report && "postShelf=na" in report && "partial" in report)
                    check("cacheSet=" !in report && gate.returned.get() == 0L)
                } else {
                    check("cacheSet=" in report && "primarySet=" !in report)
                    // Host grader rejects missing paint, post-shelf frames, drops or partial target data.
                    // Return the scoped counters even on incomplete coverage so the rejection is auditable.
                }
            }
            offline()
            check(gate.count.get() == 1)
            val packed = Base64.encodeToString(report.toByteArray(), Base64.NO_WRAP)
            inst.sendStatus(2, Bundle().apply {
                putString("late_home", listOf(mode, size, (paint.get()-origin)/1_000_000,
                    if (released == 0L) -1 else (released-origin)/1_000_000, digest, packed).joinToString("|"))
            })
        } finally {
            try {
                ui { activity?.finish() }
                if (activity != null) await(3_000, "Activity not stopped") { ui { activity?.isDestroyed == true } }
            } finally {
                gate.open.countDown()
                ui { Settings.replaceSharedForTest(null) }
            }
        }
    }
}
