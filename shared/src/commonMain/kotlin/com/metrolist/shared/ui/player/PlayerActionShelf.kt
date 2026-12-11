package com.metrolist.shared.ui.player

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.unit.dp
import com.metrolist.shared.ui.components.LocalPlayerAdaptiveBackdrop
import com.metrolist.shared.ui.components.LocalPlayerControlBlendMode
import com.metrolist.shared.ui.components.PlayerControlColors
import com.metrolist.shared.ui.design.expressive.components.MiniPlayerFinish
import com.metrolist.shared.ui.design.expressive.components.dayGlass
import com.metrolist.shared.ui.design.expressive.components.nightGlass
import com.metrolist.shared.ui.theme.rememberReducedMotion

/** Flat paint behind the original action row; never samples artwork or changes queue gesture bounds. */
@Composable
internal fun PlayerActionShelf(finish: MiniPlayerFinish, quietTools: Boolean, content: @Composable (Modifier) -> Unit) {
    val outer = Modifier.fillMaxWidth()
    if (finish == MiniPlayerFinish.STANDARD) {
        content(outer.padding(horizontal = 16.dp).padding(bottom = 8.dp))
        return
    }
    val scheme = MaterialTheme.colorScheme
    val dark = scheme.surface.luminance() < 0.5f
    val ink = if (dark) nightGlass else dayGlass
    val shape = RoundedCornerShape(if (quietTools) 5.dp else 24.dp)
    val rail = outer.padding(horizontal = 8.dp).padding(bottom = 8.dp)
    val durationScale = rememberCoroutineScope().coroutineContext[MotionDurationScale]?.scaleFactor ?: 1f
    val flat = finish == MiniPlayerFinish.SOLID_GLASS || durationScale <= 0f || rememberReducedMotion()
    val paint = if (flat || quietTools) {
        rail.background(ink.face, shape)
    } else {
        val brush = remember(ink) { Brush.horizontalGradient(listOf(ink.light, ink.face, ink.shade)) }
        rail.background(brush, shape)
    }
    val colors = remember(scheme, ink) {
        scheme.copy(
            surface = ink.face, onSurface = ink.text, onSurfaceVariant = ink.secondary,
            primary = ink.action, onPrimary = ink.onAction, secondary = ink.action, onSecondary = ink.onAction,
            secondaryContainer = ink.sideButton, onSecondaryContainer = ink.text,
        )
    }
    PlayerControlColors(
        com.metrolist.shared.ui.components.LocalQuietPlayerTools provides quietTools,
        LocalPlayerAdaptiveBackdrop provides false,
        LocalPlayerControlBlendMode provides BlendMode.SrcOver,
        darkBackdrop = dark, colorScheme = colors,
    ) {
        content((if (quietTools) paint else paint.border(1.dp, ink.rim, shape)).padding(horizontal = 8.dp))
    }
}
