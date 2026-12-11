package com.metrolist.shared.youtube.playback

import com.metrolist.innertubex.extraction.StreamResolveException
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.selects.select
import kotlinx.coroutines.withTimeoutOrNull

// The caller supplies the existing permitted extraction branches. No network request or policy here.
internal suspend fun <T : Any> raceExistingAudioAttempts(
    waitMs: Long,
    attempt: suspend (alternate: Boolean) -> Result<T?>,
    onAlternate: (timedOut: Boolean) -> Unit = {},
): Result<T?> = coroutineScope {
    val direct = async { attempt(false) }
    val early = withTimeoutOrNull(waitMs) { direct.await() }
    if (early != null) {
        val trySabr =
            when (val error = early.exceptionOrNull()) {
                null -> {
                    early.getOrNull() == null
                }

                is StreamResolveException -> {
                    when (error.reason) {
                        StreamResolveException.Reason.UNAVAILABLE,
                        StreamResolveException.Reason.NO_PLAYABLE_STREAM,
                        StreamResolveException.Reason.NETWORK,
                        -> true

                        else -> false
                    }
                }

                else -> {
                    false
                }
            }
        if (!trySabr) return@coroutineScope early
    }
    onAlternate(early == null)
    val sabr = async { attempt(true) }
    try {
        val first =
            early ?: select {
                direct.onAwait { it }
                sabr.onAwait { it }
            }
        if (first.getOrNull() != null) return@coroutineScope first
        val directResult = direct.await()
        val sabrResult = sabr.await()
        val directError = directResult.exceptionOrNull()
        val sabrError = sabrResult.exceptionOrNull()
        when {
            directResult.getOrNull() != null -> directResult

            sabrResult.getOrNull() != null -> sabrResult

            sabrError is ExtractionDeferred || directError == null -> sabrResult

            directError is StreamResolveException && directError.reason == StreamResolveException.Reason.UNAVAILABLE &&
                sabrError is StreamResolveException && sabrError.reason != StreamResolveException.Reason.UNAVAILABLE
            -> sabrResult

            else -> directResult
        }
    } finally {
        direct.cancel()
        sabr.cancel()
    }
}
