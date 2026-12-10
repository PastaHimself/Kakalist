package com.metrolist.shared.playback

import com.metrolist.shared.playlistimport.RustPlaylistNative

/**
 * An explicit administrator-selected local library only; no auto-download, default load or network.
 */
object RustQueueNative {
    @JvmStatic
    private external fun planV1(op: Int, count: Int, selected: Int, args: IntArray): IntArray?

    internal fun planner(path: String?): QueueEditPlanner? {
        if (path.isNullOrBlank()) return null
        return loadedPlanner(path, null)
    }

    private fun loadedPlanner(path: String?, onNativeEdit: (() -> Unit)?): QueueEditPlanner? {
        if (!RustPlaylistNative.loadForQueue(path)) return null
        return QueueEditPlanner { op, count, selected, args ->
            try {
                planV1(op, count, selected, args)?.also { onNativeEdit?.invoke() }
            } catch (_: LinkageError) {
                null
            }
        }
    }

    /**
     * Android only opts in through its verified build property. Never accepts a user-provided path.
     */
    fun createBundled(onNativeEdit: (() -> Unit)? = null): MusicQueue =
        MusicQueue(loadedPlanner(null, onNativeEdit))

    fun create(path: String?): MusicQueue = MusicQueue(planner(path))
}
