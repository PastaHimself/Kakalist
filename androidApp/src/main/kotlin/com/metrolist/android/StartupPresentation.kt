package com.metrolist.android

import androidx.compose.runtime.staticCompositionLocalOf

internal val LocalStartupPresentation = staticCompositionLocalOf<StartupPresentation?> { null }

internal class StartupPresentation {
    var contentLaidOut = false
    var homeRequired = false
    var homeLaidOut = false
    var homeCacheReady = false
    var avatarReady = true

    fun keepSplash(
        startupReady: Boolean,
        recovering: Boolean,
        restoringBackup: Boolean,
    ): Boolean {
        if (recovering || restoringBackup) return false
        // The layout already provides placeholders for cache content and artwork.
        // Their readiness is useful for diagnostics, not a reason to block the first frame.
        return !startupReady || !contentLaidOut || (homeRequired && !homeLaidOut)
    }
}
