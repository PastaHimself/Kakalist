package com.metrolist.android.perf

import android.os.Build
import androidx.test.platform.app.InstrumentationRegistry
import com.metrolist.android.App
import com.metrolist.android.BuildConfig
import com.metrolist.android.locale.AppLocale
import com.metrolist.shared.auth.AuthManager
import com.metrolist.shared.model.Chip
import com.metrolist.shared.model.HomeSection
import com.metrolist.shared.model.SongItem
import com.metrolist.shared.settings.Settings
import com.metrolist.shared.state.GlobalYouTube
import com.metrolist.shared.state.applyContentRegion
import com.metrolist.shared.viewmodels.HomeViewModel.HomeUiState
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.Json
import org.junit.Assume.assumeTrue
import org.junit.Test

/** Only writes synthetic, local, metadata-only shelf rows. No network, playback or test-only screen. */
class HomeMenuPerfFixture {
    private val chipCount: Int
        get() = when (InstrumentationRegistry.getArguments().getString("syntheticChipCount")) {
            null, "24" -> 24
            "3" -> 3
            else -> error("Unsupported synthetic chip count")
        }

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
        val (key, locale) = actualHomeIdentity(app)
        val shelves = List(8) { shelf ->
            HomeSection("Bench shelf ${shelf + 1}", List(12) { row ->
                val n = (12 * shelf + row + 1).toString().padStart(3, '0')
                SongItem("perf-home-$n", "Bench track $n", null, emptyList(), null,
                    duration = 120L, musicVideoType = "MUSIC_VIDEO_TYPE_ATV", isLocal = true)
            }, isListStyle = true)
        }
        val state = HomeUiState(data = shelves, sections = shelves,
            contentLocaleSignature = locale, sessionKey = key,
            chips = List(chipCount) { Chip("Bench chip $it", params = "bench-$it") })
        val codec = Json { classDiscriminator = "_type" }
        Settings.shared.defaultOpenTab = "HOME"
        Settings.shared.lastHomePageJson = codec.encodeToString(HomeUiState.serializer(), state)
        Settings.shared.flush() // Complete persistence before the instrumentation process exits.
        check(codec.decodeFromString(HomeUiState.serializer(), Settings.shared.lastHomePageJson) == state)
    }

    private fun actualHomeIdentity(app: App): Pair<String, String> {
        // Original MetrolistApp applies the device content locale before creating Home.
        GlobalYouTube.applyContentRegion(
            contentCountry = Settings.shared.contentCountry,
            contentLanguage = Settings.shared.contentLanguage,
            systemLocale = AppLocale.systemLocale(app),
        )
        val tube=GlobalYouTube.innerTube
        val snapshot=tube.sessionSnapshot()
        val key=Class.forName("com.metrolist.shared.viewmodels.HomeViewModelKt")
            .getMethod("homeCacheSessionKey", snapshot.javaClass).invoke(null, snapshot) as String
        return key to tube.locale.let { "${it.hl}:${it.gl}" }
    }

    @Test
    fun verifySeedSurvivesFreshProcess() {
        assumeTrue(InstrumentationRegistry.getArguments().getString("syntheticPerf") == "1")
        check(BuildConfig.DEBUG && (Build.HARDWARE.contains("ranchu") || Build.HARDWARE.contains("goldfish")))
        val app=InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as App
        runBlocking { withTimeout(45_000) { app.startup.await() } }
        check(!AuthManager().isLoggedIn && app.onboardingManager.isComplete && Settings.shared.defaultOpenTab=="HOME")
        AuthManager().restorePersistedSession()
        val (session, locale)=actualHomeIdentity(app)
        val state=Json { classDiscriminator="_type" }.decodeFromString(HomeUiState.serializer(),Settings.shared.lastHomePageJson)
        check(state.contentLocaleSignature==locale) { "Synthetic Home locale changed across restart" }
        check(state.sessionKey==session) { "Synthetic Home session changed across restart" }
        check(state.chips == List(chipCount) { Chip("Bench chip $it", params = "bench-$it") })
        check(state.sections.size==8 && state.sections.sumOf { it.items.size }==96)
    }
}
