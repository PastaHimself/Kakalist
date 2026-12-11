@file:Suppress("DEPRECATION", "DEPRECATION_ERROR")
package com.metrolist.shared.ui.player

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.*
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.LifecycleRegistry
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.metrolist.shared.settings.Settings
import com.metrolist.shared.ui.components.PlayerPrimaryControls
import com.metrolist.shared.ui.components.DynamicNotificationPill
import com.metrolist.shared.ui.design.expressive.components.MiniPlayerFinish
import com.metrolist.shared.playback.SleepTimerState
import com.russhwolf.settings.MapSettings
import java.io.File
import kotlin.test.*

@OptIn(ExperimentalComposeUiApi::class)
class HandsetDesignRevisionTest {
    @Test fun compareActualControlAndNotificationComposables() {
        val prior = Settings.sharedOverrideForTest()
        Settings.replaceSharedForTest(Settings(MapSettings()))
        try {
            val owner = object : LifecycleOwner { override val lifecycle = LifecycleRegistry.createUnsafe(this).apply { currentState = Lifecycle.State.RESUMED } }
            for ((width, fontScale) in listOf(320 to 1.3f, 393 to 1f)) for (dark in listOf(false, true)) for (compact in listOf(false,true)) {
                val scheme = if (dark) darkColorScheme() else lightColorScheme()
                val contrast = listOf(scheme.onSurface, scheme.surface).map { it.luminance() }.sorted()
                assertTrue((contrast[1]+0.05f)/(contrast[0]+0.05f) >= 4.5f)
                var plays=0; var prev=0; var next=0
                val notice = object : SnackbarData {
                    override val visuals = object : SnackbarVisuals {
                        override val message = "This track could not play. Try another track or check your connection."
                        override val duration = SnackbarDuration.Short
                        override val actionLabel: String? = null
                        override val withDismissAction = false
                    }
                    override fun performAction() {}
                    override fun dismiss() {}
                }
                val scene = ImageComposeScene(width, 405, Density(1f, fontScale), LayoutDirection.Ltr) {
                    CompositionLocalProvider(LocalLifecycleOwner provides owner) { MaterialTheme(colorScheme = scheme) {
                        Column(Modifier.fillMaxSize().background(scheme.surface).padding(horizontal = 10.dp)) {
                            if (!compact) DynamicNotificationPill(notice, quietPlayer = false)
                            Spacer(Modifier.height(16.dp))
                            PlayerEditionTrackTitle("Together in the morning light (live in Helsinki)", "fixture", true,
                                compact, MaterialTheme.typography.titleLarge, scheme.onSurface) {}
                            Text("Night Ferry", color = scheme.onSurfaceVariant, style = MaterialTheme.typography.bodyMedium)
                            Spacer(Modifier.height(18.dp))
                            if (compact) HandsetTimeline(true, 0, false, notice.visuals.message, scheme.onSurface) {}
                            PlayerPrimaryControls(false,false,"Play","Pause",{prev++},{plays++},{next++},
                                modifier=Modifier.fillMaxWidth(),buttonHeight=72.dp,handsetEdition=compact,
                                sideButtonContentColor=scheme.onSurface)
                            Spacer(Modifier.height(8.dp))
                            PlayerBottomControls(sleepTimerState = SleepTimerState(), onShowSleepTimer = {},
                                isShuffleOn = false,onToggleShuffle = null, repeatMode=0,onToggleRepeat={},
                                navigationBarBottomPadding=0.dp,onOpenQueue={},onShowPlayerMenu={},isLyricsVisible=false,
                                onIsLyricsVisibleChange={},showSleepTimerButton=false,touchTarget=48.dp,compactHandleSpace=true,
                                shelfFinish=MiniPlayerFinish.GLASS,quietTools=compact)
                        }
                    }
                    }
                }
                try {
                    val bytes = scene.render().use { img -> requireNotNull(img.encodeToData()).use { it.bytes } }
                    if (compact) {
                        fun walk(n:SemanticsNode):List<SemanticsNode> = listOf(n)+n.children.flatMap(::walk)
                        val nodes=scene.semanticsOwners.flatMap { walk(it.rootSemanticsNode) }
                        val title = nodes.first { n -> n.config.getOrNull(SemanticsProperties.Text)?.any { it.text.startsWith("Together in the morning") } == true && n.config.getOrNull(SemanticsActions.GetTextLayoutResult) != null }
                        val layouts = mutableListOf<androidx.compose.ui.text.TextLayoutResult>()
                        assertTrue(title.config[SemanticsActions.GetTextLayoutResult].action!!.invoke(layouts))
                        assertTrue(layouts.single().lineCount in 1..if (fontScale >= 1.2f) 3 else 2)
                        assertFalse(layouts.single().isLineEllipsized(layouts.single().lineCount - 1))
                        for (action in listOf("Previous","Play","Next")) {
                            val n=nodes.single { it.config.getOrNull(SemanticsProperties.ContentDescription)?.contains(action)==true && it.config.getOrNull(SemanticsActions.OnClick)!=null }
                            assertTrue(n.boundsInRoot.width>=48 && n.boundsInRoot.height>=48)
                            assertTrue(n.config[SemanticsActions.OnClick].action!!.invoke())
                        }
                        assertEquals(listOf(1,1,1),listOf(prev,plays,next))
                        assertTrue(nodes.any { n -> n.config.getOrNull(SemanticsProperties.Text)?.any { it.text==notice.visuals.message }==true })
                    }
                    System.getenv("KAKALIST_R2_PROOF")?.let { dir -> File(dir,"controls-$width-${if(dark)"night" else "day"}-${if(compact)"after" else "before"}.png").apply { parentFile.mkdirs();writeBytes(bytes) } }
                } finally { scene.close() }
            }
        } finally { Settings.replaceSharedForTest(prior) }
    }
}
