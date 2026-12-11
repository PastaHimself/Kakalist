package com.metrolist.android.playback

import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.asSharedFlow

object PlaybackSnackbarEvents {
    data class Notice(val message: String, val failedSongId: String? = null, val requestId: Long? = null)
    private val _messages = MutableSharedFlow<Notice>(extraBufferCapacity = 1)
    val messages = _messages.asSharedFlow()

    fun emit(message: String, failedSongId: String? = null, requestId: Long? = null) {
        _messages.tryEmit(Notice(message, failedSongId, requestId))
    }
}
