package com.metrolist.shared.recommendations

import com.metrolist.shared.playlistimport.RustPlaylistNative

/** Kotlin/ART owns all arrays. Bundled library only; nothing is loaded during feature-off startup. */
internal object RustRecommendationNative {
    @JvmStatic private external fun classifyV1(action: Int, origin: Int, end: Int, audibleMs: Long, durationMs: Long): Int
    @JvmStatic private external fun rankV1(frame: LongArray): IntArray?

    // Explicit entry point for a scoped worker. No URL, media ID, or path is accepted by JNI.
    fun bundled(): RankBackend? = if (RustPlaylistNative.loadForQueue(null)) Backend else null
    internal fun forHostTest(path: String): RankBackend? = if (RustPlaylistNative.loadForQueue(path)) Backend else null

    private object Backend : RankBackend {
        override fun classify(action: Int, origin: Int, end: Int, audibleMs: Long, durationMs: Long): Int =
            try { classifyV1(action, origin, end, audibleMs, durationMs) } catch (_: LinkageError) { 0 }
        override fun rank(frame: LongArray): IntArray? =
            try { rankV1(frame) } catch (_: LinkageError) { null }
    }
}

internal interface RankBackend {
    fun classify(action: Int, origin: Int, end: Int, audibleMs: Long, durationMs: Long): Int
    fun rank(frame: LongArray): IntArray?
}
