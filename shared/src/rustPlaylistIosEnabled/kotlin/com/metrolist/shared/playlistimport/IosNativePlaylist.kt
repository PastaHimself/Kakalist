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

internal const val iosOfflineEnabled=true
internal fun iosOfflineFrame(text:String):String?{
    val input=text.encodeToByteArray();if(input.isEmpty()||input.size>8192)return null
    val output=ByteArray(8192)
    return memScoped{
        val size=alloc<ULongVar>();size.value=0uL
        val code=input.usePinned{q->output.usePinned{r->kakalist_offline_session_v1(
            q.addressOf(0).reinterpret(),input.size.convert(),r.addressOf(0).reinterpret(),output.size.convert(),size.ptr
        )}}
        if(code!=0u || size.value !in 1uL..8192uL)null else output.decodeToString(0,size.value.toInt(),throwOnInvalidSequence=true)
    }
}
