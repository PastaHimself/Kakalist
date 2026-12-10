package com.metrolist.android

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class StartupPresentationTest {
    @Test
    fun firstLaidOutHomeFrameDoesNotWaitForDecorativeWork() {
        val gate = StartupPresentation().apply {
            homeRequired = true
            avatarReady = false
            homeCacheReady = false
        }
        assertTrue(gate.keepSplash(true, false, false))
        gate.contentLaidOut = true
        assertTrue(gate.keepSplash(true, false, false))
        gate.homeLaidOut = true
        assertTrue(gate.keepSplash(false, false, false))
        assertFalse(gate.keepSplash(true, false, false))
    }

    @Test
    fun otherRoutesAndRecoveryDoNotWaitForHome() {
        val gate = StartupPresentation().apply { contentLaidOut = true }
        assertFalse(gate.keepSplash(true, false, false))
        gate.homeRequired = true
        assertFalse(gate.keepSplash(false, true, false))
        assertFalse(gate.keepSplash(false, false, true))
    }
}
