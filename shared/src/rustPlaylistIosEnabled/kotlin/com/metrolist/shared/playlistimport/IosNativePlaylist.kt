@file:OptIn(kotlinx.cinterop.ExperimentalForeignApi::class)

package com.metrolist.shared.playlistimport

import com.metrolist.shared.rustplaylistc.*
import kotlinx.cinterop.*

internal fun iosNativeRecords(text: String): List<NativePlaylistRecord>? {
    if (text.length > NATIVE_PLAYLIST_MAX_INPUT || kakalist_playlist_abi_version() != 1u)
        return null
    val input = text.encodeToByteArray()
    if (input.size > NATIVE_PLAYLIST_MAX_INPUT) return null
    return memScoped {
        val reply = alloc<KakalistPlaylistReply>()
        reply.data = null
        reply.len = 0u
        try {
            val code =
                if (input.isEmpty()) kakalist_playlist_parse_v1(null, 0u, reply.ptr)
                else
                    input.usePinned { p ->
                        kakalist_playlist_parse_v1(
                            p.addressOf(0).reinterpret(),
                            input.size.convert(),
                            reply.ptr,
                        )
                    }
            if (code != 0u || reply.len < 12u || reply.len > NATIVE_PLAYLIST_MAX_REPLY.toULong())
                return@memScoped null
            val pointer = reply.data ?: return@memScoped null
            // The managed copy survives the Rust allocation; release exactly once even if decoding
            // fails.
            val bytes = pointer.reinterpret<ByteVar>().readBytes(reply.len.toInt())
            decodeNativePlaylistFrame(bytes)
        } finally {
            kakalist_playlist_free_v1(reply.ptr)
        }
    }
}
