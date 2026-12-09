package com.metrolist.android.playback

import androidx.test.platform.app.InstrumentationRegistry
import com.metrolist.android.BuildConfig
import com.metrolist.shared.model.SongItem
import com.metrolist.shared.playback.MusicQueue
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

class RustExoQueueAndroidTest {
    @Test
    fun realExoQueuePreservesPlayingOccurrenceWithoutStartingAudio() {
        assumeTrue(BuildConfig.RUST_QUEUE_JNI)
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        // Avoid AssertionError escaping Android's main looper. Surface it on the instrumentation
        // thread.
        var result: Result<Unit>? = null
        instrumentation.runOnMainSync {
            result = runCatching {
                var nativePlans = 0
                val player =
                    ExoPlaybackPlayer(
                        instrumentation.targetContext,
                        onNativeQueueEdit = { nativePlans++ },
                    )
                try {
                    val same =
                        SongItem("fixture", "Duplicate", null, emptyList(), null, isLocal = true)
                    val last = same.copy(id = "fixture-2", title = "Last")
                    player.setQueue(listOf(same, same, last), 1, false, 0, false, false)
                    val keys = player.queueState.value.entries.map { it.key }
                    assertEquals(3, keys.toSet().size)
                    player.moveQueueItem(1, 0, null)
                    player.reorderQueue(listOf(2, 1, 0))
                    val removed = assertNotNullRemoval(player.removeQueueItems(setOf(0)))
                    assertEquals(
                        listOf(keys[0], keys[1]),
                        player.queueState.value.entries.map { it.key },
                    )
                    assertEquals(1, player.queueState.value.currentIndex)
                    player.restoreQueueItems(removed)
                    // The unchanged Kotlin queue creates a NEW occurrence for an undone removal;
                    // the two surviving duplicate occurrences and active selection must NOT change.
                    val reference =
                        MusicQueue().apply {
                            setQueue(listOf(same, same, last), 1)
                            move(1, 0)
                            reorder(listOf(2, 1, 0))
                            restore(requireNotNull(removeAt(setOf(0))))
                        }
                    assertEquals(reference.state.value, player.queueState.value)
                    val restoredKeys = player.queueState.value.entries.map { it.key }
                    assertNotEquals(keys[2], restoredKeys.first())
                    assertEquals(listOf(keys[0], keys[1]), restoredKeys.drop(1))
                    assertEquals(keys[1], restoredKeys[player.queueState.value.currentIndex])
                    assertEquals(2, player.queueState.value.currentIndex)
                    assertEquals(same, player.currentSong.value)
                    assertEquals(3, nativePlans)
                    assertFalse(player.isPlaying.value)
                    assertTrue(player.queuePlaybackRequests.replayCache.isEmpty())
                } finally {
                    player.release()
                }
            }
        }
        checkNotNull(result).getOrThrow()
    }

    private fun <T : Any> assertNotNullRemoval(value: T?): T =
        requireNotNull(value) { "expected an undo record" }
}
