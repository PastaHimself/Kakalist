package com.metrolist.shared.model

import kotlinx.coroutines.CancellationException

/** Each candidate is an opaque result ID and its eligible-episode bit, never account data or a cursor. */
data class SearchCandidate(val id: String, val episode: Boolean)
data class SearchSelection(val positions: List<Int>, val keepNext: Boolean)
fun interface SearchPagePlanner {
    suspend fun select(rows: List<SearchCandidate>, episodeOnly: Boolean, hasNext: Boolean, repeatedNext: Boolean): SearchSelection
}

/** Failure is reversible: use precisely the existing Kotlin precedence (distinct first, then filter). */
suspend fun selectSearchPage(
    items: List<YTItem>,
    filter: SearchFilter?,
    continuation: String?,
    repeatedNext: Boolean,
    planner: SearchPagePlanner?,
): SearchResultPage {
    val episodeOnly = filter == SearchFilter.EPISODE
    fun legacy() = SearchResultPage(
        items = items.distinctBy(YTItem::id).let { if (filter == null) it else it.filterEpisodeSearchResults(filter) },
        continuation = continuation?.takeUnless { repeatedNext },
    )
    if (planner == null) return legacy()
    return try {
        val rows = items.map { SearchCandidate(it.id, it is EpisodeItem || it is SongItem && it.isPodcast) }
        val plan = planner.select(rows, episodeOnly, continuation != null, repeatedNext)
        // Reconstruct original types, not untrusted serialized models; never accept invented positions or resurrect a cursor.
        // During migration use a linear safety guard: detect missing categories/rows or an
        // alternative duplicate winner, not only invalid offsets. Preserve the original objects.
        require(plan.positions.size <= items.size && plan.keepNext == (continuation != null && !repeatedNext))
        val seen = HashSet<String>()
        var selectedCount = 0
        for ((index, row) in rows.withIndex()) {
            if (seen.add(row.id) && (!episodeOnly || row.episode)) {
                require(plan.positions.getOrNull(selectedCount++) == index)
            }
        }
        require(plan.positions.size == selectedCount)
        val selected = plan.positions.map(items::get)
        SearchResultPage(selected, continuation.takeIf { plan.keepNext })
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (_: Exception) {
        legacy()
    }
}
