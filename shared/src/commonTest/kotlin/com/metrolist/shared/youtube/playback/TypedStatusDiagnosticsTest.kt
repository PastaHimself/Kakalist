package com.metrolist.shared.youtube.playback

import com.metrolist.innertubex.InnerTubeHttpException
import com.metrolist.shared.playback.PlaybackHttpStatusCarrier
import com.metrolist.shared.playback.findPlaybackHttpStatusCode
import io.ktor.http.HttpStatusCode
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class TypedStatusDiagnosticsTest {
    private val secret = "https://example.invalid/private-track?token=CANARY"
    private fun typed(status: Int) = InnerTubeHttpException(secret, HttpStatusCode(status, secret))
    private class Carrier(cause: Throwable) : Exception(cause), PlaybackHttpStatusCarrier {
        override val playbackHttpStatusCode: Int = 418
    }

    @Test fun onlyNumericTypedFailuresAreAdded() {
        for (code in listOf(400, 429, 503, 599)) {
            val nested = IllegalStateException(secret, typed(code))
            val details = throwableDiagnostics(nested)
            assertEquals(mapOf("exceptionChain" to "IllegalStateException -> InnerTubeHttpException",
                "exceptionTypes" to "IllegalStateException,InnerTubeHttpException", "httpStatus" to code.toString()), details)
            assertNull(nested.findPlaybackHttpStatusCode()) // Operational status is unchanged.
        }
    }

    @Test fun keepsExistingStatusAndDoesNotGuessFromText() {
        assertEquals("418", throwableDiagnostics(Carrier(typed(503)))["httpStatus"])
        for (status in listOf(200, 302, 399, 600)) assertNull(throwableDiagnostics(typed(status))["httpStatus"])
        assertNull(throwableDiagnostics(IllegalStateException("HTTP 503 $secret"))["httpStatus"])
        assertNull(throwableDiagnostics(null)["httpStatus"])
    }
}
