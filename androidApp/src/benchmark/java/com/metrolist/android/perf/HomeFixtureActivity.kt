package com.metrolist.android.perf

import android.os.Bundle
import android.widget.Button
import android.widget.TextView
import androidx.activity.ComponentActivity
import androidx.lifecycle.lifecycleScope
import com.metrolist.android.App
import com.metrolist.android.locale.AppLocale
import com.metrolist.shared.auth.AuthManager
import com.metrolist.shared.model.Chip
import com.metrolist.shared.model.HomeSection
import com.metrolist.shared.model.SongItem
import com.metrolist.shared.settings.Settings
import com.metrolist.shared.state.GlobalYouTube
import com.metrolist.shared.state.applyContentRegion
import com.metrolist.shared.viewmodels.HomeViewModel.HomeUiState
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.Json

/** Explicit opt-in; no supplied intent data, account, arbitrary file, URI or connectivity. */
class HomeFixtureActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        check(packageName == "com.metrolist.music.benchmark")
        setContentView(Button(this).apply {
            text = "Prepare 96 synthetic Home tracks in the isolated benchmark app"
            setOnClickListener {
                isEnabled = false
                lifecycleScope.launch {
                    try {
                        val app = application as App
                        withTimeout(45_000) { app.startup.await() }
                        check(app.infrastructureReady && !app.recovery.isRecovering)
                        check(!AuthManager().isLoggedIn && Settings.shared.lastHomePageJson.isBlank())
                        if (!app.onboardingManager.isComplete) app.completeOnboarding(sendCrashReports = false)
                        AuthManager().restorePersistedSession()
                        GlobalYouTube.applyContentRegion(
                            contentCountry = Settings.shared.contentCountry,
                            contentLanguage = Settings.shared.contentLanguage,
                            systemLocale = AppLocale.systemLocale(app),
                        )
                        val tube = GlobalYouTube.innerTube
                        val shelves = List(8) { shelf ->
                            HomeSection("Bench shelf ${shelf+1}", List(12) { row ->
                                val n = (12*shelf+row+1).toString().padStart(3,'0')
                                SongItem("perf-home-$n", "Bench track $n", null, emptyList(), null,
                                    duration = 120L, musicVideoType = "MUSIC_VIDEO_TYPE_ATV", isLocal = true)
                            }, isListStyle = true)
                        }
                        val state = HomeUiState(data = shelves, sections = shelves,
                            contentLocaleSignature = tube.locale.let { "${it.hl}:${it.gl}" },
                            sessionKey = BenchmarkHomeKey.derive(tube.sessionSnapshot()),
                            chips = List(24) { Chip("Bench chip $it", params = "bench-$it") })
                        val json = Json { classDiscriminator = "_type" }
                        Settings.shared.defaultOpenTab = "HOME"
                        Settings.shared.lastHomePageJson = json.encodeToString(HomeUiState.serializer(), state)
                        Settings.shared.flush()
                        check(json.decodeFromString(HomeUiState.serializer(), Settings.shared.lastHomePageJson) == state)
                        show("Ready. Close setup and open Kakalist Benchmark to profile the real Home.")
                    } catch (e: CancellationException) { throw e }
                    catch (_: Exception) { show("Not prepared. Use only a fresh, empty benchmark install. Existing data was not cleared.") }
                }
            }
        })
    }
    private fun show(message: String) = setContentView(TextView(this).apply { text = message })
}
