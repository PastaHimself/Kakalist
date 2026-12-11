package com.metrolist.shared.youtube.playback

import com.metrolist.innertubex.InnerTubeHttpException
import com.metrolist.innertubex.extraction.StreamResolveException
import io.ktor.client.plugins.HttpRequestTimeoutException
import kotlinx.coroutines.TimeoutCancellationException
import kotlinx.io.IOException

internal class PlaybackCooldownCause(val rateLimited: Boolean) : Exception()

internal enum class StreamFailurePresentation { RATE_LIMITED, COOLDOWN, REJECTED, NETWORK, UNEXPECTED }

// Keep the resolver's operational category, cancellation, and retry decisions unchanged.
// Only this boundary knows the error was originally untyped; never expose its raw message.
internal fun unexpectedStreamFailure(error: Exception): StreamResolveException =
    StreamResolveException(
        reason = StreamResolveException.Reason.NETWORK,
        message = "Unable to fetch stream data from YouTube.",
        cause = error,
    )

internal fun StreamResolveException.networkPresentation(): StreamFailurePresentation {
    var current: Throwable? = cause
    if (current == null) return StreamFailurePresentation.NETWORK
    var transport = false
    var depth = 0
    while (depth++ < 12) {
        when (val item = current ?: break) {
            is PlaybackCooldownCause -> return if (item.rateLimited) StreamFailurePresentation.RATE_LIMITED else StreamFailurePresentation.COOLDOWN
            is InnerTubeHttpException -> {
                if (item.status.value == 429) return StreamFailurePresentation.RATE_LIMITED
                if (item.status.value in setOf(401, 403)) return StreamFailurePresentation.REJECTED
            }
            is IOException, is HttpRequestTimeoutException, is TimeoutCancellationException -> transport = true
        }
        current = current?.cause
    }
    return if (transport) StreamFailurePresentation.NETWORK else StreamFailurePresentation.UNEXPECTED
}
