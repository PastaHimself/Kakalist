package com.metrolist.shared.playback

import com.metrolist.shared.playlistimport.RustPlaylistNative

/**
 * An explicit administrator-selected local library only; no auto-download, default load or network.
 */
object RustQueueNative {
    @JvmStatic
    private external fun planV1(op: Int, count: Int, selected: Int, args: IntArray): IntArray?

    internal fun planner(path: String?): QueueEditPlanner? {
        if (path.isNullOrBlank() || !RustPlaylistNative.loadForQueue(path)) return null
        return QueueEditPlanner { op, count, selected, args ->
            try {
                planV1(op, count, selected, args)
            } catch (_: LinkageError) {
                null
            }
        }
    }

    fun create(path: String?): MusicQueue = MusicQueue(planner(path))
}
