package com.metrolist.shared.playlistimport

import kotlin.test.*

class NativePlaylistFrameTest {
    @Test
    fun rejectsMalformedAndTruncatedFramesBeforeMakingRecords() {
        val magic = byteArrayOf(75, 75, 77, 51, 85, 1, 13, 10)
        fun n(i: Int) =
            byteArrayOf((i ushr 24).toByte(), (i ushr 16).toByte(), (i ushr 8).toByte(), i.toByte())
        val ref = "🌲.mp3".encodeToByteArray()
        val normal = magic + n(1) + n(ref.size) + ref + byteArrayOf(0)
        assertEquals(
            listOf(NativePlaylistRecord("🌲.mp3", null)),
            decodeNativePlaylistFrame(normal),
        )
        for (size in normal.indices) assertNull(decodeNativePlaylistFrame(normal.copyOf(size)))
        for (b in
            listOf(
                magic + n(100001),
                magic + n(-1),
                magic + n(1) + n(10000) + byteArrayOf(0),
                magic + n(1) + n(1) + byteArrayOf(-1, 0),
                normal + byteArrayOf(0),
                normal.copyOf().also { it[it.lastIndex] = 3 },
            )) assertNull(decodeNativePlaylistFrame(b))
        assertEquals(emptyList(), decodeNativePlaylistFrame(magic + n(0)))
    }
}
