package com.metrolist.android.playback

import com.metrolist.android.playback.PrivateSelectionStart.Action
import com.metrolist.shared.model.SongItem
import org.junit.Assert.assertEquals
import org.junit.Test

class PrivateSelectionStartTest {
    private val target = SongItem("B", "Selected", null, emptyList(), null, isLocal = true, playlistOccurrenceId = "set:3")
    private val issued = PrivateTransport(command = 10, request = 11, browse = 12)

    private fun start(previous: Long = 7L, fromPaused: Boolean = true) =
        PrivateSelectionStart(previous, fromPaused, target, issued)

    @Test
    fun metadataAloneCannotStartOutgoingAudioAndCommittedTapIsConsumedOnce() {
        val handoff = start()
        // The same WAV can occur in two different sets: check the player instance too.
        assertEquals(Action.WAIT, handoff.ready(7, "B", "set:3", issued, false))
        assertEquals(Action.WAIT, handoff.ready(0, "B", "set:3", issued, false))
        assertEquals(Action.WAIT, handoff.ready(8, "A", "set:3", issued, false))
        assertEquals(Action.WAIT, handoff.ready(8, "B", "set:1", issued, false))
        assertEquals(Action.RESUME, handoff.ready(8, "B", "set:3", issued, false))
        assertEquals(Action.ACCEPT, handoff.ready(8, "B", "set:3", issued, false))
    }

    @Test
    fun newerCommandsQueueRequestsAndSelectionsWinEvenIfStillPaused() {
        for (newer in listOf(issued.copy(command = 11), issued.copy(request = 12), issued.copy(browse = 13))) {
            val handoff = start()
            assertEquals(Action.ACCEPT, handoff.ready(8, "B", "set:3", newer, false))
            assertEquals(Action.ACCEPT, handoff.ready(8, "B", "set:3", issued, false))
        }
    }

    @Test
    fun noImplicitResumeForColdLaunchRestoreOrAlreadyPlayingSource() {
        assertEquals(Action.ACCEPT, start(previous = 0).ready(8, "B", "set:3", issued, false))
        assertEquals(Action.ACCEPT, start(fromPaused = false).ready(8, "B", "set:3", issued, false))
        assertEquals(Action.ACCEPT, start().ready(8, "B", "set:3", issued, true))
    }
}
