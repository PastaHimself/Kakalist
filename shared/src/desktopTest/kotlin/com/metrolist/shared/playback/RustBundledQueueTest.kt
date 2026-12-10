package com.metrolist.shared.playback

import com.metrolist.shared.model.SongItem
import kotlin.test.*
import org.junit.Assume.assumeTrue

class RustBundledQueueTest {
    @Test
    fun packagedNameLoadsAndSharesNativeLibraryWithPlaylistParsing() {
        assumeTrue(System.getProperty("kakalist.test.bundled.jni") == "true")
        val song = SongItem("demo", "Demo", null, emptyList(), null)
        var nativeCalls = 0
        val q = RustQueueNative.createBundled { nativeCalls++ }
        q.setQueue(listOf(song, song), 1)
        val key = q.state.value.entries[1].key
        q.move(1, 0)
        assertEquals(1, nativeCalls)
        assertEquals(key, q.state.value.entries[q.currentIndex.value].key)
        assertEquals(
            1,
            assertNotNull(
                    com.metrolist.shared.playlistimport.RustPlaylistNative.records(
                        "#EXTM3U\naudio.ogg\n",
                        null,
                    )
                )
                .size,
        )
        q.reorder(listOf(1, 0))
        assertEquals(2, nativeCalls)
    }
}
