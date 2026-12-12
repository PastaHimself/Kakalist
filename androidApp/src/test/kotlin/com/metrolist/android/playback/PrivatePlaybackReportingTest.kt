package com.metrolist.android.playback

import com.metrolist.shared.model.SongItem
import com.metrolist.shared.settings.Settings
import com.metrolist.shared.utils.redactPrivatePlaybackIds
import com.metrolist.shared.youtube.playback.PlaybackEventKind
import com.metrolist.shared.youtube.playback.PlaybackEventLog
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import com.russhwolf.settings.MapSettings
import java.lang.reflect.Proxy
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Test

class PrivatePlaybackReportingTest {
    private val regular = SongItem("ordinary", "Ordinary", null, emptyList(), null)
    private val local = regular.copy(id = "local_regular", isLocal = true)
    private val privateWav = local.copy(id = "local_rust_session_" + "a".repeat(64))

    @Test
    fun privateIncomingOutgoingAndFailureIdsCannotBecomeCrashContext() {
        assertTrue(isPrivatePlaybackReport(privateWav.id, regular.id))
        assertTrue(isPrivatePlaybackReport(regular.id, privateWav.id))
        assertTrue(isPrivatePlaybackReport(null, null, privateWav.id))
        assertFalse(isPrivatePlaybackReport(local.id, regular.id, regular.id))
        assertFalse(isPrivatePlaybackReport(null, null))
    }

    @Test
    fun formattedDebugAndApplicationEventsDoNotExposePrivateHashes() {
        val message = "previous=${privateWav.id} now=${regular.id} private=${privateWav.id}"
        assertEquals("previous=<private-local> now=ordinary private=<private-local>", redactPrivatePlaybackIds(message))
        assertSame(regular.id, redactPrivatePlaybackIds(regular.id))
        try {
            PlaybackEventLog.info(PlaybackEventKind.PLAYER, "Starting", videoId = privateWav.id)
            assertEquals("<private-local>", PlaybackEventLog.events.value.last().videoId)
            PlaybackEventLog.info(PlaybackEventKind.PLAYER, "Next", videoId = regular.id,
                details = mapOf("previousResourceId" to privateWav.id))
            assertEquals(regular.id, PlaybackEventLog.events.value.last().videoId)
            assertFalse(PlaybackEventLog.events.value.takeLast(2).any { it.toLogLine().contains(privateWav.id) })
        } finally {
            PlaybackEventLog.clear()
        }
    }

    @Test
    fun discordInputClearsOnlyForPrivateLocalItems() {
        // syncDiscordState clears presence on null, before building buttons or URLs.
        assertNull(privateWav.forAndroidReporting())
        assertNull(null.forAndroidReporting())
        assertSame(regular, regular.forAndroidReporting())
        assertSame(local, local.forAndroidReporting())
        val notPrivate = privateWav.copy(isLocal = false)
        assertSame(notPrivate, notPrivate.forAndroidReporting())
    }

    @Test
    fun privatePlaybackFinishesPriorSessionAndCannotAccumulateOrFlushHistory() = runBlocking {
        val prior = Settings.sharedOverrideForTest()
        try {
            Settings.replaceSharedForTest(Settings(MapSettings()).apply { historyDuration = 1f })
            val current = MutableStateFlow<SongItem?>(privateWav)
            val playing = MutableStateFlow(true)
            val player = Proxy.newProxyInstance(
                AndroidPlaybackPlayer::class.java.classLoader,
                arrayOf(AndroidPlaybackPlayer::class.java),
            ) { _, method, _ ->
                when (method.name) {
                    "getCurrentSong" -> current
                    "isPlaying", "getIsPlaying" -> playing
                    else -> error("Unexpected call: " + method.name)
                }
            } as AndroidPlaybackPlayer
            var time = 0L
            val written = mutableListOf<Pair<String, Long>>()
            val history = AndroidListeningHistory(player, this, { song, ms -> written.add(song.id to ms) }, { time })
            history.onPlaybackState(regular, playing = true, newPlayback = true)
            time += 1500
            history.onPlaybackState(privateWav, playing = true, newPlayback = true)
            time += 5000
            history.setEnabled(false)
            history.setEnabled(true) // The current song is still private.
            time += 5000
            history.onPlaybackState(local, playing = true, newPlayback = true)
            time += 2000
            history.onPlaybackState(privateWav, playing = true, newPlayback = true)
            time += 5000
            history.flush()?.join()
            assertEquals(listOf(regular.id to 1500L, local.id to 2000L), written)
        } finally {
            Settings.replaceSharedForTest(prior)
        }
    }
}
