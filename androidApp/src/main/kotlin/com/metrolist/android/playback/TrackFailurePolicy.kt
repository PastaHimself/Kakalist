package com.metrolist.android.playback

/** UI visibility policy only. Request IDs distinguish adjacent occurrences of the same recording. */
internal fun shouldPresentTrackFailure(notice: PlaybackSnackbarEvents.Notice, connected: Boolean,
    selectedSongId: String?, selectedRequestId: Long, playing: Boolean, ready: Boolean): Boolean =
    connected && notice.failedSongId != null && notice.failedSongId == selectedSongId &&
        notice.requestId == selectedRequestId && !playing && !ready
