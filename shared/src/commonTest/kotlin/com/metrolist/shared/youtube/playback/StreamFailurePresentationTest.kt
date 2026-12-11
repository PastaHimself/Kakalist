package com.metrolist.shared.youtube.playback

import com.metrolist.innertubex.InnerTubeHttpException
import com.metrolist.innertubex.extraction.StreamResolveException
import io.ktor.http.HttpStatusCode
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.delay
import kotlinx.coroutines.test.runTest
import kotlinx.io.IOException
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class StreamFailurePresentationTest {
    @Test
    fun providerCooldownIsNotDnsAndCannotBeRetriedEarly() = runTest {
        var clock = 0L
        val policy = ExtractionCooldown({ clock }, { 0L })
        val first = assertFailsWith<StreamResolveException> {
            policy.run { policy.response(429, "12", "synthetic") }
        }
        assertEquals(StreamFailurePresentation.RATE_LIMITED, first.networkPresentation())
        var entered = false
        clock = 11_999L
        val held = assertFailsWith<StreamResolveException> { policy.run { entered = true } }
        assertFalse(entered)
        assertEquals(StreamFailurePresentation.RATE_LIMITED, held.networkPresentation())
        clock = 12_000L
        policy.run { entered = true }
        assertTrue(entered)
        val ordinary = assertFailsWith<StreamResolveException> {
            policy.run { policy.transportFailure("a"); policy.transportFailure("b") }
        }
        assertEquals(StreamFailurePresentation.COOLDOWN, ordinary.networkPresentation())
    }

    @Test
    fun statusesAndUnexpectedFailuresDoNotMasqueradeAsTransport() {
        assertEquals(StreamFailurePresentation.REJECTED, unexpectedStreamFailure(InnerTubeHttpException("fixture", HttpStatusCode.Forbidden)).networkPresentation())
        assertEquals(StreamFailurePresentation.NETWORK, unexpectedStreamFailure(IOException("fixture")).networkPresentation())
        assertEquals(StreamFailurePresentation.UNEXPECTED, unexpectedStreamFailure(IllegalStateException("fixture")).networkPresentation())
    }

    @Test
    fun authorizedResultsSurviveRaceAndRestrictionsDoNotStartAlternate() = runTest {
        val network = StreamResolveException(StreamResolveException.Reason.NETWORK, "fixture")
        val denied = StreamResolveException(StreamResolveException.Reason.AGE_RESTRICTED, "fixture")
        var count = 0
        suspend fun race(action: suspend (Boolean) -> Result<String?>) =
            raceExistingAudioAttempts(5, action, onAlternate = { count++ })
        assertEquals("own-local-audio",race { if (it) Result.success("own-local-audio") else Result.failure(network) }.getOrThrow())
        assertEquals("own-local-audio",race { if (it) Result.success("own-local-audio") else awaitCancellation() }.getOrThrow())
        assertEquals("own-local-audio",race { if (it) Result.failure(network) else { delay(10); Result.success("own-local-audio") } }.getOrThrow())
        val before = count
        assertEquals(denied, race { if (it) error("not authorized") else Result.failure(denied) }.exceptionOrNull())
        assertEquals(before,count)
    }
}
