package com.metrolist.shared.playlistimport

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNotNull
import kotlin.test.assertNull

class IosRustPlaylistTest {
    @Test
    fun actualPickerParserUsesRustAndRetainsIosImportPolicy() {
        val s =
            "#EXTM3U\n#METROLIST:TITLE-ONLY\n#EXTINF:1,🌲 - 雪\nhttps://youtu.be/dQw4w9WgXcQ\n#METROLIST:ARTIST-LENGTH:6\n#EXTINF:2,😀 - A - 曲\nhttps://youtu.be/dQw4w9WgXcQ\n"
        val parsed = assertNotNull(iosNativeRecords(s))
        assertEquals(2, parsed.size)
        assertEquals("" to "🌲 - 雪", parsed[0].label)
        assertEquals("😀 - A" to "曲", parsed[1].label)
        assertEquals(
            UniversalPlaylistParser.prepareFile(s, "m.m3u8", "Mix", "File"),
            prepareIosPlaylistFile(s, "m.m3u8", "Mix", "File"),
        )
        assertNull(iosNativeRecords("a\u0000b"))
        assertNull(iosNativeRecords("x".repeat(NATIVE_PLAYLIST_MAX_INPUT + 1)))
        val local =
            prepareIosPlaylistFile("#EXTM3U\nfile:///private/no.mp3\n", "a.m3u", "Local", "File")
        assertFailsWith<ImportException> { UniversalPlaylistParser.importableTracks(local.tracks) }
    }
}
