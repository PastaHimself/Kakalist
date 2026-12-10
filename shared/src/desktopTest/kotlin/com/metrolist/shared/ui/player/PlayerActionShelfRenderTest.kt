@file:Suppress("DEPRECATION", "DEPRECATION_ERROR")
package com.metrolist.shared.ui.player

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import com.metrolist.shared.playback.SleepTimerState
import com.metrolist.shared.settings.Settings
import com.metrolist.shared.ui.design.expressive.components.MiniPlayerFinish
import com.russhwolf.settings.MapSettings
import java.io.ByteArrayInputStream
import java.io.File
import javax.imageio.ImageIO
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotEquals
import kotlin.test.assertTrue

@OptIn(ExperimentalComposeUiApi::class)
class PlayerActionShelfRenderTest {
    @Test
    fun renderAndActivateRealNowPlayingControls() {
        val prior = Settings.sharedOverrideForTest()
        Settings.replaceSharedForTest(Settings(MapSettings()))
        try {
            for (dark in listOf(false, true)) {
                for ((finish, scale) in listOf(MiniPlayerFinish.GLASS to 1f, MiniPlayerFinish.SOLID_GLASS to 1f, MiniPlayerFinish.GLASS to 0f)) {
                    var queued = 0
                    var lyrics = false
                    val scene = ImageComposeScene(420, 68, Density(1f), LayoutDirection.Ltr, kotlinx.coroutines.Dispatchers.Unconfined + object : MotionDurationScale {
                        override val scaleFactor = scale
                    }) {
                        MaterialTheme(colorScheme = if (dark) darkColorScheme() else lightColorScheme()) {
                            PlayerBottomControls(
                                sleepTimerState = SleepTimerState(), onShowSleepTimer = {},
                                isShuffleOn = false, onToggleShuffle = null, repeatMode = 0, onToggleRepeat = {},
                                navigationBarBottomPadding = 0.dp, onOpenQueue = { queued++ }, onShowPlayerMenu = {},
                                isLyricsVisible = false, onIsLyricsVisibleChange = { lyrics = it },
                                showSleepTimerButton = false, touchTarget = 48.dp, shelfFinish = finish, compactHandleSpace = true,
                            )
                        }
                    }
                    try {
                        val bytes = scene.render().use { img -> requireNotNull(img.encodeToData()).use { it.bytes } }
                        val pixels = ImageIO.read(ByteArrayInputStream(bytes))
                        // In the gap between the two button groups, not a control fill.
                        val left = pixels.getRGB(270, 30)
                        val right = pixels.getRGB(320, 30)
                        if (finish == MiniPlayerFinish.GLASS && scale > 0) assertNotEquals(left, right) else assertEquals(left, right)
                        fun walk(n: SemanticsNode): List<SemanticsNode> = listOf(n) + n.children.flatMap(::walk)
                        val nodes = scene.semanticsOwners.flatMap { walk(it.rootSemanticsNode) }
                        for (label in listOf("Queue", "Lyrics")) {
                            val button = nodes.single { node ->
                                node.config.getOrNull(SemanticsProperties.ContentDescription)?.contains(label) == true &&
                                    node.config.getOrNull(SemanticsActions.OnClick) != null
                            }
                            assertTrue(button.boundsInRoot.width >= 48 && button.boundsInRoot.height >= 48, "$label: ${button.boundsInRoot}")
                            assertTrue(button.config[SemanticsActions.OnClick].action?.invoke() == true)
                        }
                        assertTrue(lyrics && queued == 1)
                        System.getenv("KAKALIST_GLASS_PROOF_DIR")?.let { dir ->
                            File(dir, "actions-${if (dark) "night" else "day"}-${finish.name}-$scale.png").apply { parentFile.mkdirs(); writeBytes(bytes) }
                        }
                    } finally { scene.close() }
                }
            }
        } finally { Settings.replaceSharedForTest(prior) }
    }
}
