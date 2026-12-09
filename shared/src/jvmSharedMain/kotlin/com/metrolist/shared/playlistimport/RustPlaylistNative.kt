package com.metrolist.shared.playlistimport

import java.io.ByteArrayInputStream
import java.io.DataInputStream
import java.io.File
import java.io.IOException
import java.nio.ByteBuffer
import java.nio.charset.StandardCharsets

/**
 * One pointer-free ABI; Kotlin/ART own all arrays. Never load native code from the playlist
 * directory or URI.
 */
object RustPlaylistNative {
    private const val MAX_INPUT = 4 * 1024 * 1024
    private const val MAX_REPLY = 8 * 1024 * 1024
    private val magic = byteArrayOf(75, 75, 77, 51, 85, 1, 13, 10)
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

    data class Record(val reference: String, val label: Pair<String, String>?)

    /**
     * Returns null for native absence, rejection/limits or malformed wire; caller retains Kotlin
     * policy and fallback.
     */
    fun records(text: String, libraryPath: String?): List<Record>? {
        if (text.length > MAX_INPUT) return null
        val raw = text.toByteArray(Charsets.UTF_8)
        if (raw.size > MAX_INPUT) return null
        return try {
            load(libraryPath)
            val reply = parseV1(raw) ?: return null
            if (reply.size !in 12..MAX_REPLY) return null
            DataInputStream(ByteArrayInputStream(reply)).use { input ->
                if (!ByteArray(8).also(input::readFully).contentEquals(magic)) throw IOException()
                val n = input.readInt()
                if (n !in 0..100000 || n > input.available() / 5) throw IOException()
                fun string(): String {
                    val size = input.readInt()
                    if (size !in 0..input.available()) throw IOException()
                    val bytes = ByteArray(size).also(input::readFully)
                    return StandardCharsets.UTF_8.newDecoder()
                        .decode(ByteBuffer.wrap(bytes))
                        .toString()
                }
                val result = ArrayList<Record>(n)
                repeat(n) {
                    val ref = string()
                    if (ref.isBlank() || '\u0000' in ref) throw IOException()
                    val label =
                        when (input.readUnsignedByte()) {
                            0 -> null
                            1 -> string() to string()
                            else -> throw IOException()
                        }
                    result.add(Record(ref, label))
                }
                if (input.available() != 0) throw IOException()
                result
            }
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
        if (enabled && fileName.substringAfterLast('.').lowercase() in setOf("m3u", "m3u8")) {
            val rows = records(text, libraryPath)
            if (rows != null)
                return ImportedPlaylistData(
                    title = title,
                    source = source,
                    tracks =
                        rows.mapNotNull {
                            UniversalPlaylistParser.fromM3uRecord(
                                it.reference,
                                it.label,
                                resolveLocalReference,
                            )
                        },
                )
        }
        return UniversalPlaylistParser.prepareFile(
            text,
            fileName,
            title,
            source,
            resolveLocalReference,
        )
    }
}
