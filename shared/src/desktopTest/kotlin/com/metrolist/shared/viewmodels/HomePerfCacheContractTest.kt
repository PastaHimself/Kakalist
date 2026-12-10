package com.metrolist.shared.viewmodels

import androidx.compose.ui.unit.dp
import com.metrolist.shared.model.HomeSection
import com.metrolist.shared.model.SongItem
import com.metrolist.shared.settings.Settings
import com.metrolist.shared.ui.screens.HomeContentText
import com.metrolist.shared.ui.screens.HomeShelfBuilder
import com.metrolist.shared.viewmodels.HomeViewModel.HomeUiState
import com.russhwolf.settings.MapSettings
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull

class HomePerfCacheContractTest {
    @Test
    fun signedOutFixtureSurvivesProductionCacheAndShelfPreparationButNeverCrossesSessions() {
        val prior = Settings.sharedOverrideForTest()
        Settings.replaceSharedForTest(Settings(MapSettings()))
        try {
            val shelves = List(8) { i ->
                HomeSection("Bench shelf ${i+1}", List(12) { j ->
                    val n=(i*12+j+1).toString().padStart(3,'0')
                    SongItem("perf-home-$n", "Bench track $n", null, emptyList(), null,
                        duration=120L,musicVideoType="MUSIC_VIDEO_TYPE_ATV",isLocal=true)
                }, isListStyle=true)
            }
            val key="synthetic-local-session"; val locale="en:US"
            val initial=HomeUiState(data=shelves,sections=shelves,sessionKey=key,contentLocaleSignature=locale)
            val snapshot=homeCacheJson.decodeFromString<HomeUiState>(
                homeCacheJson.encodeToString(HomeUiState.serializer(),initial))
            assertNull(cachedHomeStateForSession(snapshot,locale,"other"))
            assertNull(cachedHomeStateForSession(snapshot,"other",key))
            val restored=assertNotNull(cachedHomeStateForSession(snapshot,locale,key)).startupSnapshot().asOfflineSnapshot()
            val text=HomeContentText("Moods","Speed dial","Releases","Similar","Podcasts","Charts","Albums",
                "Editorial","Recap","Shuffle","Play","Keep listening","Picks","Forgotten","Loading","Retry","Unavailable")
            val prepared=HomeShelfBuilder.build(restored,text,380.dp)
            assertEquals(shelves.map { it.title },prepared.map { it.title })
            assertEquals(shelves.flatMap { it.items.map { row -> row.id } }, prepared.flatMap { it.items.map { row -> row.id } })
        } finally { Settings.replaceSharedForTest(prior) }
    }
}
