package com.metrolist.shared.ui.design.expressive.components

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import kotlin.test.Test
import kotlin.test.assertTrue

class MiniPlayerGlassContrastTest {
    @Test
    fun labelsAndControlsRemainLegibleAcrossBothTiersAndThemes() {
        for (ink in listOf(dayGlass, nightGlass)) {
            for (surface in listOf(ink.light, ink.face, ink.shade)) {
                assertContrast(ink.text, surface, 4.5f)
                assertContrast(ink.secondary, surface, 4.5f)
            }
            assertContrast(ink.onAction, ink.action, 4.5f)
            assertContrast(ink.text, ink.sideButton, 4.5f)
        }
    }

    private fun assertContrast(a: Color, b: Color, minimum: Float) {
        val x = a.luminance()
        val y = b.luminance()
        val ratio = (maxOf(x, y) + 0.05f) / (minOf(x, y) + 0.05f)
        assertTrue(ratio >= minimum, "Contrast was $ratio instead of at least $minimum")
    }
}
