package com.metrolist.desktop.playlistimport

import com.metrolist.desktop.state.playback.validatedLocalMediaUrl
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.File
import java.nio.file.Files

class DesktopRustPlaylistImportTest {
    @Test
    fun bothEnginesFeedTheSameDestinationPickerAndValidation() {
        // Generic legacy suites need no Rust binary; the migration workflow always supplies a freshly built one.
        val setting = System.getenv("KAKALIST_TEST_RUST_BIN")
        assumeTrue("requires the opt-in Rust integration job", setting != null)
        val engine = File(requireNotNull(setting))
        check(engine.isAbsolute && engine.canExecute())
        val dir = Files.createTempDirectory("kakalist-import-screen").toFile()
        try {
            dir.resolve("sound.wav").writeBytes(byteArrayOf(0))
            val playlist = dir.resolve("demo.m3u8")
            playlist.writeText(
                "#EXTM3U\n#METROLIST:TITLE-ONLY\n#EXTINF:1,Title - not artist\nsound.wav\n" +
                    "#METROLIST:ARTIST-LENGTH:6\n#EXTINF:2,😀 - A - Track\nsound.wav\n" +
                    "#EXTINF:-1,Video\nhttps://youtu.be/dQw4w9WgXcQ\n" +
                    "https://example.org/remote.mp3\nmissing.wav\n",
            )
            fun parse(setting: String?) = prepareDesktopPlaylistFile(playlist, "File", setting) {
                validatedLocalMediaUrl(it, dir.toPath())
            }
            val old = parse(null)
            val new = parse(engine.absolutePath)
            assertEquals(old, new)
            assertEquals(5, new.tracks.size)
            assertEquals("demo", new.title)
            assertEquals("File", new.source)
            assertNull(new.csv)
            assertEquals("Title - not artist", new.tracks[0].customTitle)
            assertEquals("dQw4w9WgXcQ", new.tracks[2].videoId)
            assertNotNull(new.tracks[0].directReference)
            assertEquals(true, new.tracks[0].isResolvedLocalReference)
            assertEquals(false, new.tracks[4].isResolvedLocalReference)
        } finally {
            dir.deleteRecursively()
        }
    }
}
