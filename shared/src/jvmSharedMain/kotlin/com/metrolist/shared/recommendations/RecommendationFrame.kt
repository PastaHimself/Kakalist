package com.metrolist.shared.recommendations

/** Local metadata only. Never pass URLs, titles, account IDs, paths, or raw playback events. */
internal data class NativeKey(val track: String, val artist: String?, val tags: Long = 0)
internal data class NativeCandidate(val key: NativeKey, val popularity: Int, val release: Long)
internal data class LocalObservation(val key: NativeKey, val signal: Int, val seconds: Long)
internal enum class RecommendationSurface { Home, Mix, Discovery, Autoplay }

internal fun validToken(s: String): Boolean =
    s.length in 1..96 && s.all { it in 'A'..'Z' || it in 'a'..'z' || it in '0'..'9' || it == '-' || it == '_' }
internal fun NativeKey.valid(): Boolean = validToken(track) && (artist == null || validToken(artist))
internal fun LocalObservation.valid(): Boolean = key.valid() && signal in 1..6 && seconds >= 0

internal object RecommendationFrame {
    private const val MAX_POOL = 256
    private const val MAX_HISTORY = 96
    /** Compile only on a worker; strings stay local. Stable keys are sorted so candidate permutation
     * cannot change native tie order. Read-only rights predicates must be captured in this snapshot. */
    fun build(
        pool: List<NativeCandidate>, history: List<LocalObservation>, blocked: (String) -> Boolean,
        surface: RecommendationSurface, limit: Int, nowSeconds: Long,
    ): LongArray? {
        if (pool.size > MAX_POOL || history.size > MAX_HISTORY || limit !in 1..20 || nowSeconds < 0) return null
        if (pool.any { !it.key.valid() || it.popularity !in 0..65535 || it.release !in 0L..0xffff_ffffL } ||
            history.any { !it.valid() } || pool.map { it.key.track }.distinct().size != pool.size) return null
        val keys = pool.map { it.key } + history.map { it.key }
        val tracks = keys.map { it.track }.distinct().sorted().withIndex().associate { it.value to (it.index + 1).toLong() }
        val artists = keys.mapNotNull { it.artist }.distinct().sorted().withIndex().associate { it.value to (it.index + 1).toLong() }
        val denied = tracks.filterKeys(blocked).values
        val words = LongArray(7 + pool.size * 5 + history.size * 5 + denied.size)
        var i = 0
        fun put(x: Long) { words[i++] = x }
        fun key(k: NativeKey) { put(tracks.getValue(k.track)); put(k.artist?.let(artists::getValue) ?: 0L); put(k.tags) }
        put(1); put(nowSeconds); put(surface.ordinal + 1L); put(limit.toLong())
        put(pool.size.toLong()); put(history.size.toLong()); put(denied.size.toLong())
        pool.forEach { key(it.key); put(it.popularity.toLong()); put(it.release) }
        history.forEach { key(it.key); put(it.signal.toLong()); put(it.seconds) }
        denied.forEach(::put)
        return words
    }
    /** null means failed/invalid; a valid empty result must never request unfiltered fallback. */
    fun mapChecked(pool: List<NativeCandidate>, indices: IntArray?, limit: Int,
                   stillAllowed: (String) -> Boolean): List<String>? {
        if (indices == null || indices.size > limit || indices.any { it !in pool.indices } ||
            indices.distinct().size != indices.size) return null
        return indices.map { pool[it].key.track }.filter(stillAllowed)
    }
}
