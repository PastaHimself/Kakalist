package com.metrolist.android.perf

import android.os.Build
import androidx.test.platform.app.InstrumentationRegistry
import com.metrolist.android.App
import com.metrolist.android.BuildConfig
import com.metrolist.shared.auth.AuthManager
import com.metrolist.shared.model.Chip
import com.metrolist.shared.model.HomeSection
import com.metrolist.shared.model.SongItem
import com.metrolist.shared.settings.Settings
import com.metrolist.shared.state.GlobalYouTube
import com.metrolist.shared.viewmodels.HomeViewModel.HomeUiState
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.Json
import org.junit.Assume.assumeTrue
import org.junit.Test

/** Only writes synthetic, local, metadata-only shelf rows. No network, playback or test-only screen. */
class HomeMenuPerfFixture {
    @Test
    fun seedSignedOutHome() {
        assumeTrue(InstrumentationRegistry.getArguments().getString("syntheticPerf") == "1")
        check(BuildConfig.DEBUG && (Build.HARDWARE.contains("ranchu") || Build.HARDWARE.contains("goldfish")))
        val inst = InstrumentationRegistry.getInstrumentation()
        val app = inst.targetContext.applicationContext as App
        runBlocking { withTimeout(45_000) { app.startup.await() } }
        check(!AuthManager().isLoggedIn && Settings.shared.lastHomePageJson.isBlank()) {
            "A fresh signed-out profile with an empty Home cache is required."
        }
        inst.runOnMainSync {
            check(!app.recovery.isRecovering && app.infrastructureReady)
            if (!app.onboardingManager.isComplete) app.completeOnboarding(sendCrashReports = false)
        }
        // Match HomeViewModel initialization on the subsequent fresh process, without networking.
        // Never derive a fixture key from a transient, pre-restore InnerTube session.
        AuthManager().restorePersistedSession()
        val tube = GlobalYouTube.innerTube
        val snapshot = tube.sessionSnapshot()
        // Use the real internal cache key without making it part of the production public API.
        val key = Class.forName("com.metrolist.shared.viewmodels.HomeViewModelKt")
            .getMethod("homeCacheSessionKey", snapshot.javaClass).invoke(null, snapshot) as String
        val shelves = List(8) { shelf ->
            HomeSection("Bench shelf ${shelf + 1}", List(12) { row ->
                val n = (12 * shelf + row + 1).toString().padStart(3, '0')
                SongItem("perf-home-$n", "Bench track $n", null, emptyList(), null,
                    duration = 120L, musicVideoType = "MUSIC_VIDEO_TYPE_ATV", isLocal = true)
            }, isListStyle = true)
        }
        val state = HomeUiState(data = shelves, sections = shelves,
            contentLocaleSignature = tube.locale.let { "${it.hl}:${it.gl}" }, sessionKey = key,
            chips = List(24) { Chip("Bench chip $it", params = "bench-$it") })
        val codec = Json { classDiscriminator = "_type" }
        Settings.shared.defaultOpenTab = "HOME"
        Settings.shared.lastHomePageJson = codec.encodeToString(HomeUiState.serializer(), state)
        check(codec.decodeFromString(HomeUiState.serializer(), Settings.shared.lastHomePageJson) == state)
    }
}
