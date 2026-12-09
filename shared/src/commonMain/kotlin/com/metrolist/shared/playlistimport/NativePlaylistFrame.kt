package com.metrolist.shared.playlistimport

/** Shared checked decoder for in-process JVM and Apple ABIs, never opens a path or URL. */
data class NativePlaylistRecord(val reference: String, val label: Pair<String, String>?)

internal const val NATIVE_PLAYLIST_MAX_INPUT = 4 * 1024 * 1024
internal const val NATIVE_PLAYLIST_MAX_REPLY = 8 * 1024 * 1024

internal fun decodeNativePlaylistFrame(b: ByteArray): List<NativePlaylistRecord>? {
    if (b.size !in 12..NATIVE_PLAYLIST_MAX_REPLY) return null
    val magic = byteArrayOf(75, 75, 77, 51, 85, 1, 13, 10)
    if (magic.indices.any { b[it] != magic[it] }) return null
    var p = 8
    fun int(): Int {
        require(b.size - p >= 4)
        var n = 0
        repeat(4) { n = (n shl 8) or (b[p++].toInt() and 255) }
        return n
    }
    fun string(): String {
        val n = int()
        require(n in 0..b.size - p)
        val s = b.decodeToString(p, p + n, throwOnInvalidSequence = true)
        p += n
        return s
    }
    return try {
        val count = int()
        if (count !in 0..100000 || count > (b.size - p) / 5) return null
        val records = ArrayList<NativePlaylistRecord>(count)
        repeat(count) {
            val reference = string()
            if (reference.isBlank() || '\u0000' in reference || p >= b.size) return null
            val label =
                when (b[p++].toInt()) {
                    0 -> null
                    1 -> string() to string()
                    else -> return null
                }
            records.add(NativePlaylistRecord(reference, label))
        }
        records.takeIf { p == b.size }
    } catch (_: IllegalArgumentException) {
        null
    } catch (_: CharacterCodingException) {
        null
    }
}

internal fun prepareWithNativeRecords(
    text: String,
    fileName: String,
    title: String,
    source: String,
    resolve: (String) -> String?,
    rows: () -> List<NativePlaylistRecord>?,
): ImportedPlaylistData {
    if (fileName.substringAfterLast('.').lowercase() in setOf("m3u", "m3u8")) {
        val parsed = rows()
        if (parsed != null)
            return ImportedPlaylistData(
                title = title,
                source = source,
                tracks =
                    parsed.mapNotNull {
                        UniversalPlaylistParser.fromM3uRecord(it.reference, it.label, resolve)
                    },
            )
    }
    return UniversalPlaylistParser.prepareFile(text, fileName, title, source, resolve)
}
