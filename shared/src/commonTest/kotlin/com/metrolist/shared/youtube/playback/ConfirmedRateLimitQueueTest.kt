package com.metrolist.shared.youtube.playback

import com.metrolist.innertubex.InnerTubeHttpException
import com.metrolist.innertubex.extraction.StreamResolveException
import com.metrolist.shared.playback.PlaybackFailureCategory
import com.metrolist.shared.playback.PlaybackFailureClassifier
import com.metrolist.shared.playback.PlaybackRecoveryAction
import com.metrolist.shared.playback.PlaybackRecoveryBudget
import com.metrolist.shared.playback.PlaybackRecoveryPolicy
import io.ktor.http.HttpStatusCode
import kotlinx.coroutines.test.runTest
import kotlinx.io.IOException
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith

class ConfirmedRateLimitQueueTest {
    private fun decision(error: Throwable) =
        PlaybackRecoveryPolicy.decide(
            PlaybackFailureClassifier.fromThrowable(error),
            PlaybackRecoveryBudget.starting(0L),
            nowMs = 0L,
        ).action

    @Test
    fun confirmedThrottleStopsQueueRecoveryWithoutShorteningRetryAfter() = runTest {
        var now = 0L
        var transportEntries = 0
        var resolverEntries = 0
        val cooldown = ExtractionCooldown({ now }, { 0L })
        suspend fun resolve(): StreamResolveException {
            resolverEntries++
            return assertFailsWith {
                cooldown.run {
                    transportEntries++
                    cooldown.response(429, "12", "synthetic")
                }
            }
        }

        val first = resolve()
        val action = decision(first)
        // The Android queue stops on NONE; otherwise at least one unnecessary resolver entry follows.
        if (action != PlaybackRecoveryAction.NONE) resolve()
        assertEquals(1, resolverEntries)
        assertEquals(PlaybackRecoveryAction.NONE, action)
        assertEquals(PlaybackFailureCategory.RATE_LIMIT, PlaybackFailureClassifier.fromThrowable(first))
        now = 11_999L
        assertEquals(PlaybackRecoveryAction.NONE, decision(resolve()))
        assertEquals(1, transportEntries)
        now = 12_000L
        assertEquals("allowed", cooldown.run { transportEntries++; "allowed" })
        assertEquals(2, transportEntries)
    }

    @Test
    fun onlyTypedPositiveSignalsChangeQueuePolicy() = runTest {
        val cooldown = ExtractionCooldown({ 0L }, { 0L })
        val ordinary = assertFailsWith<StreamResolveException> {
            cooldown.run { cooldown.transportFailure("one"); cooldown.transportFailure("two") }
        }
        assertEquals(PlaybackRecoveryAction.INVALIDATE_NETWORK, decision(ordinary))
        assertEquals(PlaybackRecoveryAction.INVALIDATE_NETWORK, decision(unexpectedStreamFailure(IOException("429"))))
        assertEquals(PlaybackFailureCategory.NETWORK, PlaybackFailureClassifier.fromThrowable(
            unexpectedStreamFailure(InnerTubeHttpException("fixture", HttpStatusCode.Forbidden)),
        ))
        assertEquals(PlaybackRecoveryAction.NONE, decision(
            unexpectedStreamFailure(InnerTubeHttpException("fixture", HttpStatusCode.TooManyRequests)),
        ))
        val age = StreamResolveException(StreamResolveException.Reason.AGE_RESTRICTED, "fixture")
        assertEquals(PlaybackFailureCategory.UNAVAILABLE, PlaybackFailureClassifier.fromThrowable(age))
        assertEquals(PlaybackRecoveryAction.NONE, decision(age))
    }
}
