package com.metrolist.android.playlistimport

import android.net.Uri
import androidx.test.platform.app.InstrumentationRegistry
import com.metrolist.android.BuildConfig
import com.metrolist.shared.playlistimport.RustPlaylistNative
import java.io.File
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

class RustPlaylistAndroidTest {
    @Test
    fun bundledLibraryReadsContentResolverInputButDoesNotRelaxAndroidPolicy() = runBlocking {
        assumeTrue("Explicitly opted-in migration build", BuildConfig.RUST_PLAYLIST_JNI)
        val text =
            "#EXTM3U\n#METROLIST:TITLE-ONLY\n#EXTINF:1,🌲 - 雪\nhttps://youtu.be/dQw4w9WgXcQ\n"
        assertEquals(
            "🌲 - 雪",
            requireNotNull(RustPlaylistNative.records(text, null)).single().label?.second,
        )
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val f = File.createTempFile("rust-playlist-", ".m3u8", context.cacheDir)
        try {
            f.writeBytes(
                byteArrayOf(0xff.toByte(), 0xfe.toByte()) + text.toByteArray(Charsets.UTF_16LE)
            )
            val data =
                readPlaylistFile(context, Uri.fromFile(f), "test.m3u8", "Test", "File").getOrThrow()
            assertEquals("dQw4w9WgXcQ", data.tracks.single().videoId)
            assertEquals("🌲 - 雪", data.tracks.single().customTitle)
            f.writeText("#EXTM3U\nfile:///not-permitted/private.mp3\n")
            assertTrue(
                readPlaylistFile(context, Uri.fromFile(f), "local.m3u", "Local", "File").isFailure
            )
        } finally {
            f.delete()
        }
        Unit
    }
}
