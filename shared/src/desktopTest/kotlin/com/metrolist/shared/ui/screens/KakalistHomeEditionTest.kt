@file:Suppress("DEPRECATION", "DEPRECATION_ERROR")
package com.metrolist.shared.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.LifecycleRegistry
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.metrolist.shared.model.ArtistTiny
import com.metrolist.shared.model.SongItem
import com.metrolist.shared.settings.Settings
import com.metrolist.shared.viewmodels.HomeViewModel.HomeUiState
import com.russhwolf.settings.MapSettings
import java.io.File
import kotlin.test.*

@OptIn(ExperimentalComposeUiApi::class)
class KakalistHomeEditionTest {
    private val songs = listOf("After the rain", "Meridian", "Midsummer").mapIndexed { i, t ->
        SongItem("fixture$i", t, null, listOf(ArtistTiny(null, listOf("Night Ferry", "Atlas Room", "Hana Vale")[i])), null)
    }
    private fun shelf(items: List<SongItem>) = HomeShelf("source", "Quick picks", items, HomeShelfStyle.SONG_LIST)
    @Test fun shortHomeMoreIsGestureFreeAndDisappearsWhenExhausted() {
        var count = 0
        val available = mutableStateOf(true)
        val scene = ImageComposeScene(320, 220, Density(1f, 1.3f), LayoutDirection.Ltr) {
            MaterialTheme {
                KakalistHomeMasthead(onLoadMore = if (available.value) ({ count++; available.value = false }) else null) {}
            }
        }
        try {
            fun matches(): List<SemanticsNode> {
                scene.render().close()
                fun walk(n: SemanticsNode): List<SemanticsNode> = listOf(n) + n.children.flatMap(::walk)
                return scene.semanticsOwners.flatMap { walk(it.rootSemanticsNode) }.filter { n ->
                    n.config.getOrNull(SemanticsProperties.Text)?.any { it.text == "Show more" } == true &&
                        n.config.contains(SemanticsActions.OnClick)
                }
            }
            val action = matches().single()
            assertTrue(action.boundsInRoot.width >= 48 && action.boundsInRoot.height >= 48)
            assertTrue(action.config[SemanticsActions.OnClick].action!!.invoke())
            assertEquals(1, count)
            assertTrue(matches().isEmpty())
        } finally { scene.close() }
    }

    @Test fun spotlightRespectsAvailabilityAndSourceOrder() {
        val excluded = songs[1].copy(isUnavailable = true)
        val shelves = listOf(shelf(listOf(excluded, songs[0], songs[0], songs[2])))
        assertEquals(listOf(songs[0], songs[2]), homeEditionCovers(shelves) { true }.map { it.item })
        assertTrue(homeEditionCovers(shelves) { false }.isEmpty())
        assertTrue(homeEditionCovers(emptyList()) { true }.isEmpty())
    }

    @Test fun localAlbumArtReachesRealSpotlightWithoutCroppingTheSleeve() {
        val dir = java.nio.file.Files.createTempDirectory("kakalist-sleeve-test").toFile()
        val f = File(dir, "test-sleeve.png")
        val src = java.awt.image.BufferedImage(100, 100, java.awt.image.BufferedImage.TYPE_INT_RGB)
        val g = src.createGraphics()
        try {
            g.color = java.awt.Color(0x12507C); g.fillRect(0, 0, 100, 100)
            g.color = java.awt.Color(0xFAC355); g.fillOval(30, 20, 35, 35)
            g.color = java.awt.Color(0x27758B); g.fillPolygon(intArrayOf(0,48,100), intArrayOf(85,39,90), 3)
            g.color = java.awt.Color(0xDA5569); g.fillRect(0, 87, 100, 13)
        } finally { g.dispose() }
        javax.imageio.ImageIO.write(src, "png", f)
        val cover = HomeCover(songs[0].copy(thumbnail=f.toURI().toString()), "Quick picks", false)
        val scene = ImageComposeScene(393, 342, Density(1f), LayoutDirection.Ltr) {
            MaterialTheme(colorScheme = darkColorScheme()) {
                Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.surface)) {
                    KakalistHomeCoverRail(listOf(cover, HomeCover(songs[1], "Quick picks", false)), {}, null)
                }
            }
        }
        try {
            var bytes = byteArrayOf()
            var shown = false
            for (attempt in 0 until 80) {
                bytes = scene.render().use { img -> requireNotNull(img.encodeToData()).use { it.bytes } }
                val output = javax.imageio.ImageIO.read(bytes.inputStream())
                fun contains(rgb: Int): Boolean = (0 until output.width step 2).any { x -> (0 until output.height step 2).any { y -> output.getRGB(x,y) and 0xffffff == rgb } }
                if (contains(0xFAC355) && contains(0xDA5569)) { shown = true; break }
                Thread.sleep(25)
            }
            assertTrue(shown, "Decode and preserve both the sun and bottom strip on the actual local cover")
            System.getenv("KAKALIST_HOME_PROOF")?.let { File(it, "real-local-sleeve.png").apply { parentFile.mkdirs();writeBytes(bytes) } }
        } finally { scene.close(); f.delete(); dir.delete() }
    }

    @Test fun editorialShelvesKeepTwoReadableSleevesAndAnActionablePeek() {
        val old = Settings.sharedOverrideForTest()
        Settings.replaceSharedForTest(Settings(MapSettings()))
        val dir = java.nio.file.Files.createTempDirectory("record-store").toFile()
        try {
            val owner = object : LifecycleOwner { override val lifecycle = LifecycleRegistry.createUnsafe(this).apply { currentState = Lifecycle.State.RESUMED } }
            val text = HomeContentText("Moods","Speed dial","Releases","Similar","Podcasts","Charts","Albums","Editorial","Recap","Shuffle","Play","Keep listening","Picks","Forgotten","Loading","Retry","Unavailable")
            val painted = songs.mapIndexed { i, song ->
                val art = java.awt.image.BufferedImage(120,120,java.awt.image.BufferedImage.TYPE_INT_RGB)
                val g = art.createGraphics()
                try {
                    g.color = java.awt.Color(listOf(0x163E56,0xCC473B,0xE2B741)[i]);g.fillRect(0,0,120,120)
                    g.color = java.awt.Color(listOf(0xE9BF71,0x331F2D,0x353663)[i])
                    when (i) {
                        0 -> { g.fillOval(7,15,66,66);g.fillPolygon(intArrayOf(0,75,120), intArrayOf(119,28,119),3) }
                        1 -> repeat(4) { g.fillRect(16+it*22,15+it*6,7,90-it*12) }
                        else -> { g.fillOval(25,21,76,76);g.color=java.awt.Color(0xE2B741);g.fillOval(49,45,28,28) }
                    }
                } finally { g.dispose() }
                val file = File(dir,"cover-$i.png");javax.imageio.ImageIO.write(art,"png",file)
                song.copy(thumbnail=file.toURI().toString())
            }
            for ((width,scale) in listOf(320 to 1.3f,393 to 1f)) {
                var opened = ""
                val state = androidx.compose.foundation.lazy.LazyListState(0,0)
                val scene = ImageComposeScene(width,700,Density(1f,scale),LayoutDirection.Ltr) {
                    CompositionLocalProvider(LocalLifecycleOwner provides owner) {
                        MaterialTheme(colorScheme=darkColorScheme()) {
                            Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.surface)) {
                                HomeContent(uiState=HomeUiState(quickPicks=painted), text=text,
                                    shelves=listOf(HomeShelf("albums","Sleeve selections",painted,HomeShelfStyle.CAROUSEL,label="IN ROTATION"),shelf(painted)),
                                    listState=state, currentSongId=mutableStateOf(null),isPlaying=mutableStateOf(false),
                                    onItemClick={opened=it.id},onItemLongClick={},editorialHome=true)
                            }
                        }
                    }
                }
                try {
                    var bytes = byteArrayOf();var shown=false
                    repeat(60) {
                        if (!shown) {
                            bytes=scene.render().use { img -> requireNotNull(img.encodeToData()).use { it.bytes } }
                            val img=javax.imageio.ImageIO.read(bytes.inputStream())
                            // Require decoded art in this shelf, not a duplicate thumbnail in a later row.
                            shown=(img.width/3 until img.width step 4).any { x -> (60 until 180 step 4).any { y -> img.getRGB(x,y) and 0xffffff == 0xCC473B } }
                            if (!shown) Thread.sleep(25)
                        }
                    }
                    assertTrue(shown,"Second real album cover must be visible")
                    fun walk(n:SemanticsNode):List<SemanticsNode> = listOf(n)+n.children.flatMap(::walk)
                    val nodes=scene.semanticsOwners.flatMap { walk(it.rootSemanticsNode) }
                    val cards=nodes.filter { n -> n.config.getOrNull(SemanticsActions.OnClick)!=null && n.boundsInRoot.width in 115f..132f && n.boundsInRoot.height>=100f }
                    assertTrue(cards.any { it.boundsInRoot.left in 12f..20f } && cards.any { it.boundsInRoot.left in width*.36f..width*.52f },"Two substantial album tap areas must be visible: "+cards.map {it.boundsInRoot})
                    assertTrue(cards.first().config[SemanticsActions.OnClick].action!!.invoke());assertEquals(painted[0].id,opened)
                    System.getenv("KAKALIST_HOME_PROOF")?.let { File(it,"shelves-$width.png").apply { parentFile.mkdirs();writeBytes(bytes) } }
                } finally { scene.close() }
            }
        } finally { dir.listFiles()?.forEach {it.delete()};dir.delete();Settings.replaceSharedForTest(old) }
    }

    @Test fun renderPhoneHomeAndActivateItsActions() {
        val previous = Settings.sharedOverrideForTest()
        Settings.replaceSharedForTest(Settings(MapSettings()))
        try {
            val owner = object : LifecycleOwner {
                override val lifecycle = LifecycleRegistry.createUnsafe(this).apply { currentState = Lifecycle.State.RESUMED }
            }
            val text = HomeContentText("Moods","Speed dial","Releases","Similar","Podcasts","Charts","Albums",
                "Editorial","Recap","Shuffle","Play","Keep listening","Picks","Forgotten","Loading","Retry","Unavailable")
            for ((width, fontScale) in listOf(320 to 1.3f, 393 to 1f)) for (dark in listOf(false, true)) {
                var opened = ""
                var menu = ""
                var library = false
                var recognized = false
                var shuffled = false
                val scene = ImageComposeScene(width, 780, Density(1f, fontScale), LayoutDirection.Ltr) {
                    CompositionLocalProvider(LocalLifecycleOwner provides owner) {
                        MaterialTheme(colorScheme = if (dark) darkColorScheme() else lightColorScheme()) {
                            Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.surface)) {
                                HomeContent(
                                    uiState = HomeUiState(quickPicks = songs), text = text, shelves = listOf(shelf(songs)),
                                    onItemClick = { opened = it.id }, onItemLongClick = { menu = it.id },
                                    currentSongId = mutableStateOf(null), isPlaying = mutableStateOf(false),
                                    editorialHome = true, header = {
                                        item { KakalistHomeMasthead(onRecognize = { recognized = true }, onShuffle = { shuffled = true }) { library = true } }
                                    },
                                )
                            }
                        }
                    }
                }
                try {
                    val bytes = scene.render().use { img -> requireNotNull(img.encodeToData()).use { it.bytes } }
                    fun walk(n: SemanticsNode): List<SemanticsNode> = listOf(n) + n.children.flatMap(::walk)
                    val nodes = scene.semanticsOwners.flatMap { walk(it.rootSemanticsNode) }
                    fun SemanticsNode.hasText(t: String) = config.getOrNull(SemanticsProperties.Text)?.any { it.text == t } == true
                    val button = nodes.first { it.hasText(songs[0].title) && it.config.getOrNull(SemanticsActions.OnLongClick) != null }
                    assertTrue(button.boundsInRoot.width >= 48 && button.boundsInRoot.height >= 48)
                    assertTrue(button.config[SemanticsActions.OnClick].action!!.invoke())
                    assertTrue(button.config[SemanticsActions.OnLongClick].action!!.invoke())
                    assertEquals(songs[0].id, opened); assertEquals(opened, menu)
                    val rowMenus = nodes.filter { it.config.getOrNull(SemanticsProperties.ContentDescription)?.contains("More options") == true && it.config.contains(SemanticsActions.OnClick) }
                    assertTrue(rowMenus.isNotEmpty(), "Expected accessible row overflow")
                    val rowMenu = rowMenus.first()
                    assertTrue(rowMenu.boundsInRoot.width >= 48 && rowMenu.boundsInRoot.height >= 48)
                    menu = ""
                    assertTrue(rowMenu.config[SemanticsActions.OnClick].action!!.invoke())
                    assertTrue(songs.any { it.id == menu })
                    val shuffleButton = nodes.single { it.hasText("Shuffle") && it.config.contains(SemanticsActions.OnClick) }
                    val recognizeButton = nodes.single { it.config.getOrNull(SemanticsProperties.ContentDescription)?.any { label -> label.contains("recogn",ignoreCase=true) } == true && it.config.contains(SemanticsActions.OnClick) }
                    for (n in listOf(shuffleButton,recognizeButton)) {
                        assertTrue(n.boundsInRoot.width >= 48 && n.boundsInRoot.height >= 48)
                        assertTrue(n.config[SemanticsActions.OnClick].action!!.invoke())
                    }
                    assertTrue(shuffled && recognized)
                    val lib = nodes.single { it.hasText("Library") && it.config.getOrNull(SemanticsActions.OnClick) != null }
                    assertTrue(lib.boundsInRoot.height >= 48); assertTrue(lib.config[SemanticsActions.OnClick].action!!.invoke()); assertTrue(library)
                    val homeHeading = nodes.first { it.hasText("Home") && it.config.contains(SemanticsProperties.Heading) }
                    val homeLayout = mutableListOf<androidx.compose.ui.text.TextLayoutResult>()
                    assertTrue(homeHeading.config[SemanticsActions.GetTextLayoutResult].action!!.invoke(homeLayout))
                    assertEquals(1, homeLayout.single().lineCount, "Home should never wrap a final letter")
                    assertFalse(nodes.any { it.hasText("Spotlight") }, "Do not duplicate already visible music in a second rail")
                    System.getenv("KAKALIST_HOME_PROOF")?.let { dir -> File(dir, "home-$width-${if (dark) "night" else "day"}.png").apply { parentFile.mkdirs(); writeBytes(bytes) } }
                } finally { scene.close() }
            }
        } finally { Settings.replaceSharedForTest(previous) }
    }
}
