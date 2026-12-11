package com.metrolist.android.playback

import org.junit.Assert.*
import org.junit.Test

class TrackFailurePolicyTest {
    @Test fun onlyCurrentUnrecoveredOccurrenceOwnsTheNotice() {
        val n = PlaybackSnackbarEvents.Notice("Unable to play", "A", 33)
        fun show(song: String? = "A", id: Long = 33, connected: Boolean = true,
                 playing: Boolean = false, ready: Boolean = false) =
            shouldPresentTrackFailure(n, connected, song, id, playing, ready)
        assertTrue(show())
        assertFalse(show("B")); assertFalse(show("A",34)); assertFalse(show(null))
        assertFalse(show(connected=false)); assertFalse(show(playing=true)); assertFalse(show(ready=true))
        assertFalse(shouldPresentTrackFailure(PlaybackSnackbarEvents.Notice("SponsorBlock"),true,null,33,false,false))
    }
}
