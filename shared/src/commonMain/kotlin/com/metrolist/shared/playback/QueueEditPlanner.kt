package com.metrolist.shared.playback

/** Occurrences refer to pre-edit indices, never song IDs; no platform or playback side effects. */
internal fun interface QueueEditPlanner {
    fun plan(op: Int, count: Int, selected: Int, arguments: IntArray): IntArray?
}

internal data class OccurrenceEdit(val selected: Int, val order: IntArray)

internal fun QueueEditPlanner.checkedPlan(
    op: Int,
    count: Int,
    selected: Int,
    args: IntArray,
    remaining: Int,
    excludes: Set<Int> = emptySet(),
): OccurrenceEdit? {
    if (count !in 0..100_000 || args.size > 100_002) return null
    val raw = plan(op, count, selected, args) ?: return null
    if (raw.size != remaining + 1 || raw[0] !in -1 until remaining) return null
    val used = BooleanArray(count)
    for (i in 1 until raw.size) {
        val old = raw[i]
        if (old !in 0 until count || used[old] || old in excludes) return null
        used[old] = true
    }
    // A retained current occurrence can never silently change across an edit.
    if (selected !in excludes && (if (raw[0] < 0) -1 else raw[raw[0] + 1]) != selected) return null
    return OccurrenceEdit(raw[0], raw.copyOfRange(1, raw.size))
}
