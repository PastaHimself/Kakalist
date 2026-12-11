@file:Suppress("DEPRECATION", "DEPRECATION_ERROR")

package com.metrolist.shared.ui.design.expressive.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.LifecycleRegistry
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.metrolist.shared.model.ArtistTiny
import com.metrolist.shared.model.SongItem
import com.metrolist.shared.settings.Settings
import com.russhwolf.settings.MapSettings
import java.io.ByteArrayInputStream
import java.io.File
import javax.imageio.ImageIO
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotEquals
import kotlin.test.assertTrue

/** Direct rendering of the same Composable Android's default mini-player calls, not an emulator benchmark. */
@OptIn(ExperimentalComposeUiApi::class)
class MiniPlayerGlassRenderTest {
    @Test
    fun renderActualCompactPlayerAtPhoneWidth() {
        val prior = Settings.sharedOverrideForTest()
        Settings.replaceSharedForTest(Settings(MapSettings()))
        try {
            val owner = object : LifecycleOwner {
                override val lifecycle = LifecycleRegistry.createUnsafe(this).apply { currentState = Lifecycle.State.RESUMED }
            }
            for (dark in listOf(false, true)) {
                for (finish in listOf(MiniPlayerFinish.GLASS, MiniPlayerFinish.SOLID_GLASS)) {
                    val scheme = if (dark) darkColorScheme() else lightColorScheme()
                    var playCount = 0
                    val scene = ImageComposeScene(360, 96, density = Density(1f), layoutDirection = LayoutDirection.Ltr) {
                        CompositionLocalProvider(LocalLifecycleOwner provides owner) {
                            MaterialTheme(colorScheme = scheme) {
                                Box(Modifier.fillMaxSize().background(if (dark) Color(0xFF10181E) else Color(0xFFF9FAF8)).padding(horizontal = 8.dp), contentAlignment = Alignment.Center) {
                                    ExpressiveMiniPlayer(
                                        song = SongItem("fixture", "After the Rain", null, listOf(ArtistTiny(null, "Night Ferry")), null),
                                        isPlaying = false, isLoading = false, active = false,
                                        onTogglePlay = { playCount++ }, onSkipNext = {}, onSkipPrevious = {}, onExpand = {},
                                        canSkipNext = true, canSkipPrevious = true, playbackEnabled = true, swipeThresholdPx = 80f,
                                        isVisible = true, progress = { 0.4f }, progressAvailable = true, isLiked = false,
                                        isArtistSubscribed = false, onLike = {}, onSubscribeToggle = null, onAddToPlaylist = {},
                                        finish = finish, playbackActionLabel = "Play fixture",
                                    )
                                }
                            }
                        }
                    }
                    val bytes = try {
                        val png = scene.render().use { img -> requireNotNull(img.encodeToData()).use { it.bytes } }
                        fun walk(node: SemanticsNode): List<SemanticsNode> = listOf(node) + node.children.flatMap(::walk)
                        val button = scene.semanticsOwners.flatMap { walk(it.rootSemanticsNode) }.single { node ->
                            node.config.getOrNull(SemanticsProperties.ContentDescription)?.contains("Play fixture") == true &&
                                node.config.getOrNull(SemanticsProperties.Role) == androidx.compose.ui.semantics.Role.Button &&
                                node.boundsInRoot.width >= 48f && node.boundsInRoot.height >= 48f
                        }
                        assertTrue(button.config[SemanticsActions.OnClick].action?.invoke() == true)
                        assertTrue(playCount == 1)
                        png
                    } finally {
                        scene.close()
                    }
                    val pixels = ImageIO.read(ByteArrayInputStream(bytes))
                    // Clear strip above the controls, inside the actual clipped player (no text or artwork).
                    // Missing artwork gets the static K sleeve, not an empty tile or an image request.
                    val mark = (if (dark) nightGlass else dayGlass).action.toArgb()
                    assertTrue((25..55).sumOf { x -> (32..64).count { y -> pixels.getRGB(x, y) == mark } } > 12)
                    val left = pixels.getRGB(85, 22)
                    val right = pixels.getRGB(267, 22)
                    assertNotEquals(pixels.getRGB(1, 1), left)
                    assertEquals(left, right, "The compact dock has a steady, ungraded face in both performance tiers")
                    System.getenv("KAKALIST_GLASS_PROOF_DIR")?.let { dir ->
                        File(dir, "${if (dark) "night" else "day"}-${finish.name.lowercase()}.png").apply {
                            parentFile.mkdirs()
                            writeBytes(bytes)
                        }
                    }
                }
            }
        } finally {
            Settings.replaceSharedForTest(prior)
        }
    }
}
