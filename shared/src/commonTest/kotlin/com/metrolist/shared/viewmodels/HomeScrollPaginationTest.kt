package com.metrolist.shared.viewmodels

import com.metrolist.shared.model.Chip
import com.metrolist.shared.viewmodels.HomeViewModel.HomeUiState
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class HomeScrollPaginationTest {
    private class CountedChips(private val values: List<Chip>) : AbstractList<Chip>() {
        var reads = 0
        override val size get() = values.size
        override fun get(index: Int): Chip = values[index].also { reads++ }
    }

    @Test
    fun offscreenScrollNeverScansChipsAndEdgeChecksOncePerSnapshot() {
        val chips = CountedChips(List(24) { Chip("Genre $it", "genre-$it") })
        val state = HomeUiState(chips = chips)
        val trigger = HomePaginationTrigger()
        repeat(600) { assertFalse(trigger.shouldLoad(state, false, it.toLong())) }
        assertEquals(0, chips.reads)
        assertTrue(trigger.shouldLoad(state, true, 600))
        val atFirstEdge = chips.reads
        assertTrue(atFirstEdge > 0)
        repeat(120) { assertFalse(trigger.shouldLoad(state, true, 601L + it)) }
        assertEquals(atFirstEdge, chips.reads)
        val changed = state.copy(chipFeedGeneration = 1)
        assertTrue(trigger.shouldLoad(changed, true, 722))
        assertTrue(chips.reads > atFirstEdge)
    }

    @Test
    fun negativeCacheAndLoadingDoNotLoseNewScrollRequirement() {
        val chips = CountedChips(listOf(Chip("All")))
        val state = HomeUiState(chips = chips)
        val trigger = HomePaginationTrigger()
        repeat(100) { assertFalse(trigger.shouldLoad(state, true, it.toLong())) }
        val checked = chips.reads
        assertTrue(checked > 0)
        repeat(100) { assertFalse(trigger.shouldLoad(state, true, 100L + it)) }
        assertEquals(checked, chips.reads)
        val first = state.copy(continuation = "first")
        assertTrue(trigger.shouldLoad(first, true, 200))
        val loading = first.copy(isLoadingMore = true)
        assertFalse(trigger.shouldLoad(loading, false, 201))
        val next = first.copy(continuation = "second")
        assertFalse(trigger.shouldLoad(next, true, 201))
        assertTrue(trigger.shouldLoad(next, true, 202))
    }
}
