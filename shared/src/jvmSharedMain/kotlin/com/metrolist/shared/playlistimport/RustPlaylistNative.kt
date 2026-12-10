package com.metrolist.shared.playlistimport

import java.io.File
import java.io.IOException

/**
 * One pointer-free ABI; Kotlin/ART own all arrays. Never load native code from the playlist
 * directory or URI.
 */
object RustPlaylistNative {
    private var loaded: String? = null

    private class Unavailable : Exception()

    // Keep the JNI name stable (Android release rules explicitly preserve this class/method).
    @JvmStatic private external fun parseV1(bytes: ByteArray): ByteArray?

    @Synchronized
    private fun load(path: String?) {
        val key =
            if (path == null) "bundled"
            else {
                val f = File(path)
                if (!f.isAbsolute || !f.isFile) throw Unavailable()
                f.canonicalPath
            }
        if (loaded == key) return
        if (loaded != null) throw Unavailable()
        if (path == null) System.loadLibrary("kakalist_playlist_jni") else System.load(key)
        loaded = key
    }

    internal fun loadForQueue(path: String?): Boolean =
        try {
            load(path)
            true
        } catch (_: Unavailable) {
            false
        } catch (_: IOException) {
            false
        } catch (_: SecurityException) {
            false
        } catch (_: LinkageError) {
            false
        }

    /**
     * Returns null for native absence, rejection/limits or malformed wire; caller retains Kotlin
     * policy and fallback.
     */
    fun records(text: String, libraryPath: String?): List<NativePlaylistRecord>? {
        if (text.length > NATIVE_PLAYLIST_MAX_INPUT) return null
        val raw = text.toByteArray(Charsets.UTF_8)
        if (raw.size > NATIVE_PLAYLIST_MAX_INPUT) return null
        return try {
            load(libraryPath)
            val reply = parseV1(raw) ?: return null
            decodeNativePlaylistFrame(reply)
        } catch (_: Unavailable) {
            null
        } catch (_: LinkageError) {
            null
        } catch (_: IllegalArgumentException) {
            null
        } catch (_: IllegalStateException) {
            null
        } catch (_: IOException) {
            null
        } catch (_: SecurityException) {
            null
        }
    }

    fun prepare(
        text: String,
        fileName: String,
        title: String,
        source: String,
        enabled: Boolean,
        libraryPath: String? = null,
        resolveLocalReference: (String) -> String? = { null },
    ): ImportedPlaylistData {
        return prepareWithNativeRecords(text, fileName, title, source, resolveLocalReference) {
            if (enabled) records(text, libraryPath) else null
        }
    }
}
