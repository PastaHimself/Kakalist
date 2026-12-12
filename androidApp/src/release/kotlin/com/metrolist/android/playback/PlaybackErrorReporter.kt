package com.metrolist.android.playback

import com.metrolist.shared.model.SongItem
import com.metrolist.shared.playback.PlaybackErrorContext
import com.metrolist.shared.playback.SentryPlaybackErrorReporter
import com.metrolist.shared.utils.isCrashReportingAvailable
import com.metrolist.shared.youtube.playback.PlaybackResource

internal object PlaybackErrorReporter {
    private var lastPlaybackBreadcrumbKey: String? = null

    fun setActivePlayback(
        song: SongItem,
        resource: PlaybackResource,
    ) {
        if (isPrivatePlaybackReport(song.id, resource.videoId)) {
            clearActivePlayback()
            return
        }
        if (!isCrashReportingAvailable()) return
        val breadcrumbKey = "${song.id}:${resource.clientName}:${resource.profileId}:${resource.itag}"
        val recordBreadcrumb = lastPlaybackBreadcrumbKey != breadcrumbKey
        lastPlaybackBreadcrumbKey = breadcrumbKey
        SentryPlaybackErrorReporter.setActivePlayback(song, resource, recordBreadcrumb)
    }

    fun clearActivePlayback() {
        lastPlaybackBreadcrumbKey = null
        if (!isCrashReportingAvailable()) return
        SentryPlaybackErrorReporter.clearActivePlayback()
    }

    fun report(
        error: Throwable,
        context: PlaybackErrorContext,
    ) {
        if (isPrivatePlaybackReport(context.song?.id, context.resource?.videoId, context.videoId)) return
        if (!isCrashReportingAvailable()) return
        SentryPlaybackErrorReporter.report(
            error,
            context,
            tags =
                buildMap {
                    context.sourceName?.let { put("playback.source", it) }
                    context.retryCount?.let { put("playback.retry_count", it.toString()) }
                },
        )
    }
}
