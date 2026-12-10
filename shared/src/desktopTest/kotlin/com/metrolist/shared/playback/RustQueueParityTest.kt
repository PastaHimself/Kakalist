package com.metrolist.shared.playback

import com.metrolist.shared.model.SongItem
import kotlin.random.Random
import kotlin.test.*
import org.junit.Assume.assumeTrue

class RustQueueParityTest {
    @Test
    fun actualNativePlansMatchExistingQueueAcrossEditsUndoAndRestore() {
        val file = System.getenv("KAKALIST_TEST_PLAYLIST_JNI")
        assumeTrue("This test requires the explicit built JNI library", !file.isNullOrBlank())
        val native = assertNotNull(RustQueueNative.planner(file))
        val attempts = IntArray(4)
        val exercised = IntArray(4)
        val tracked = QueueEditPlanner { op, n, c, args ->
            attempts[op]++
            native.plan(op, n, c, args).also { if (it != null) exercised[op]++ }
        }
        val rng = Random(4482)
        val songs =
            List(12) {
                val id = (it % 3).toString()
                SongItem(id, id, null, emptyList(), null)
            }
        fun check(a: MusicQueue, b: MusicQueue) {
            assertEquals(a.state.value, b.state.value)
            assertEquals(a.snapshot(), b.snapshot())
            assertEquals(a.snapshot().displayedEntryKeys, b.snapshot().displayedEntryKeys)
            assertEquals(a.currentSong(), b.currentSong())
        }
        // Create the exact queue class/factory used by desktop PlayerState without initializing its
        // unrelated Discord, network monitoring, audio device, or persistence services in a unit
        // test.
        val real = RustQueueNative.create(file)
        val legacy = MusicQueue()
        legacy.setQueue(songs, 4)
        legacy.toggleShuffle()
        val shuffled = legacy.snapshot()
        real.restore(shuffled)
        legacy.restore(shuffled)
        val previousKey = real.state.value.entries[real.currentIndex.value].key
        for (q in listOf(real, legacy)) {
            val current = q.currentIndex.value
            q.move(current, 0)
            q.reorder(q.items.value.indices.reversed().toList())
        }
        check(real, legacy)
        assertEquals(previousKey, real.state.value.entries[real.currentIndex.value].key)
        val removeReal = assertNotNull(real.removeAt(setOf(real.currentIndex.value), true, 0))
        val removeLegacy = assertNotNull(legacy.removeAt(setOf(legacy.currentIndex.value), true, 0))
        check(real, legacy)
        real.restore(removeReal)
        legacy.restore(removeLegacy)
        check(real, legacy)
        repeat(160) { iteration ->
            val a = MusicQueue()
            val b = MusicQueue(tracked)
            val size = rng.nextInt(songs.size + 1)
            val start = rng.nextInt(-1, size + 1)
            for (q in listOf(a, b)) q.setQueue(songs.take(size), start)
            if (iteration % 2 == 0) {
                a.restoreShuffleMode(true)
                b.restoreShuffleMode(true)
            }
            repeat(24) {
                val n = a.items.value.size
                val from = rng.nextInt(-1, n + 1)
                val to = rng.nextInt(-1, n + 1)
                when (rng.nextInt(5)) {
                    0 -> {
                        val replacement =
                            if (it % 3 == 0) songs.last().copy(title = "edited") else null
                        a.move(from, to, replacement)
                        b.move(from, to, replacement)
                    }
                    1 -> {
                        val order = (0 until n).shuffled(rng)
                        a.reorder(order)
                        b.reorder(order)
                    }
                    2 -> {
                        val which = setOf(from, to)
                        val advance = rng.nextBoolean()
                        val successor = rng.nextInt(-1, n + 1)
                        val x = a.removeAt(which, advance, successor)
                        val y = b.removeAt(which, advance, successor)
                        check(a, b)
                        assertEquals(x == null, y == null)
                        if (x != null && y != null && rng.nextBoolean()) {
                            a.restore(x)
                            b.restore(y)
                        }
                    }
                    3 -> {
                        a.skipTo(to)
                        b.skipTo(to)
                    }
                    4 -> {
                        val snapA = a.snapshot()
                        val snapB = b.snapshot()
                        a.restore(snapA)
                        b.restore(snapB)
                    }
                }
                check(a, b)
            }
        }
        assertTrue(
            (1..3).all { exercised[it] > 50 && exercised[it] == attempts[it] },
            exercised.contentToString(),
        )
        // Absent library and visibly malformed native replies must retain ordinary queue semantics.
        for (q in
            listOf(
                RustQueueNative.create("/missing/kakalist-library.so"),
                MusicQueue(QueueEditPlanner { _, _, _, _ -> intArrayOf(777, 777) }),
            )) {
            q.setQueue(songs.take(3), 1)
            val keys = q.state.value.entries.map { it.key }
            q.move(1, 0)
            q.reorder(listOf(2, 1, 0))
            q.removeAt(setOf(0))
            assertEquals(listOf(keys[0], keys[1]), q.state.value.entries.map { it.key })
            assertEquals(1, q.currentIndex.value)
        }
    }
}
