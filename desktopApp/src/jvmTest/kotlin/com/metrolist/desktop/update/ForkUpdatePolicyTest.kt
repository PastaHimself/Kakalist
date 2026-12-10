package com.metrolist.desktop.update

import com.metrolist.shared.update.ForkUpdatePolicy
import kotlinx.coroutines.runBlocking
import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class ForkUpdatePolicyTest {
    @Test
    fun unknownFeedDoesNotCheckRecoverExposeCacheOrLaunchInstaller() = runBlocking {
        assertNull(ForkUpdatePolicy.source)
        assertFalse(DesktopUpdateManager.enabled)
        val release = GitHubDesktopRelease("v999.0.0", draft = false, prerelease = false, assets = emptyList())
        assertNull(DesktopUpdateManager.checkForRecovery().getOrThrow())
        assertTrue(DesktopUpdateManager.check().getOrThrow().isEmpty())
        assertTrue(DesktopUpdateManager.cachedReleases().isEmpty())
        assertFalse(DesktopUpdateManager.canInstall(release))
        var launched = false
        val attempt = DesktopUpdateManager.downloadAndLaunch(release.version) { launched = true }
        assertTrue(attempt.exceptionOrNull() is IllegalStateException)
        assertFalse(launched)
        assertNull(DesktopUpdateManager.downloadProgress.value)
    }
}
