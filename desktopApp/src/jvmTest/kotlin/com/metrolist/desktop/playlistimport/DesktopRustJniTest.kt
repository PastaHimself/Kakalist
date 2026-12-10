package com.metrolist.desktop.playlistimport

import com.metrolist.shared.playlistimport.RustPlaylistNative
import java.io.File
import java.nio.file.Files
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

class DesktopRustJniTest {
    @Test
    fun nativeAbiAndActualPickerMatchWithBoundedFallback() {
        val lib = System.getenv("KAKALIST_TEST_PLAYLIST_JNI")
        assumeTrue("requires real hosted native library", !lib.isNullOrBlank())
        val native = requireNotNull(lib)
        val root = Files.createTempDirectory("kakalist-jni-import").toFile()
        try {
            val text =
                "#EXTM3U\r\n#METROLIST:TITLE-ONLY\n#EXTINF:1,🌲 - 雪\nrelative song.mp3\n#METROLIST:ARTIST-LENGTH:6\n#EXTINF:2,😀 - A - 曲\nhttps://youtu.be/dQw4w9WgXcQ\nrelative song.mp3\n"
            val rows = requireNotNull(RustPlaylistNative.records(text, native))
            assertEquals(
                listOf("relative song.mp3", "https://youtu.be/dQw4w9WgXcQ", "relative song.mp3"),
                rows.map { it.reference },
            )
            assertEquals("" to "🌲 - 雪", rows[0].label)
            assertEquals("😀 - A" to "曲", rows[1].label)
            for ((i, bytes) in
                listOf(
                        text.toByteArray(),
                        byteArrayOf(-17, -69, -65) + text.toByteArray(),
                        byteArrayOf(-1, -2) + text.toByteArray(Charsets.UTF_16LE),
                        byteArrayOf(-2, -1) + text.toByteArray(Charsets.UTF_16BE),
                    )
                    .withIndex()) {
                val file = File(root, "mix-$i.m3u8")
                file.writeBytes(bytes)
                fun load(path: String?) =
                    prepareDesktopPlaylistFile(file, "file", null, path) {
                        if (it == "relative song.mp3") file.toURI().toString() else null
                    }
                assertEquals(load(null), load(native))
                assertEquals(load(null), load("/not-loaded/no-kakalist-library"))
                assertEquals(3, load(native).tracks.size)
            }
            val corpus =
                (0 until 128).joinToString("\n", prefix = "#EXTM3U\n", postfix = "\n") { i ->
                    val artist = if (i % 2 == 0) "😀 - A" else "櫻"
                    "#METROLIST:ARTIST-LENGTH:" +
                        artist.length +
                        "\n#EXTINF:1," +
                        artist +
                        " - 曲 " +
                        i +
                        "\nhttps://example.org/a" +
                        (i % 11) +
                        ".mp3"
                }
            for ((i, bytes) in
                listOf(
                        corpus.toByteArray(),
                        byteArrayOf(-17, -69, -65) + corpus.toByteArray(),
                        byteArrayOf(-1, -2) + corpus.toByteArray(Charsets.UTF_16LE),
                        byteArrayOf(-2, -1) + corpus.toByteArray(Charsets.UTF_16BE),
                    )
                    .withIndex()) {
                val f = File(root, "corpus-" + i + ".m3u8").apply { writeBytes(bytes) }
                assertEquals(
                    prepareDesktopPlaylistFile(f, "File", null, null) { null },
                    prepareDesktopPlaylistFile(f, "File", null, native) { null },
                )
            }
            assertNull(RustPlaylistNative.records("escape\u0000here", native))
            assertNull(RustPlaylistNative.records("x".repeat(4 * 1024 * 1024 + 1), native))
            val csv = File(root, "t.csv").apply { writeText("Title,Artist\n曲,Artist\n") }
            val oldCsv = prepareDesktopPlaylistFile(csv, "File", null, null) { null }
            val chosenCsv = prepareDesktopPlaylistFile(csv, "File", null, native) { null }
            assertEquals(oldCsv.copy(csv = null), chosenCsv.copy(csv = null))
            assertEquals(requireNotNull(oldCsv.csv).rows, requireNotNull(chosenCsv.csv).rows)
        } finally {
            root.deleteRecursively()
        }
    }
}
