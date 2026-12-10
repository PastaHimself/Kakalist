package com.metrolist.android.ui.screens

import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Test

class HomeOfflineAvailabilityTest {
    @Test fun onlineNeverQueriesOrScansCache() = runBlocking {
        var queries = 0
        var rows = 0
        val ids = object : AbstractList<String>() {
            override val size = 10_000
            override fun get(index: Int): String { rows++; return "id$index" }
        }
        val result = homeOfflineIds(false) { queries++; flow { repeat(10) { emit(ids) } } }.toList()
        assertEquals(0, queries)
        assertEquals(0, rows)
        assertEquals(listOf(emptySet<String>()), result)
    }

    @Test fun offlineTracksRealChangesAndDeduplicatesSameIds() = runBlocking {
        var queries = 0
        val result = homeOfflineIds(true) { queries++; flow {
            emit(listOf("b","a","a")); emit(listOf("a","b")); emit(listOf("a")); emit(emptyList())
        } }.toList()
        assertEquals(1, queries)
        assertEquals(listOf(setOf("a","b"),setOf("a"),emptySet()), result)
    }
}
