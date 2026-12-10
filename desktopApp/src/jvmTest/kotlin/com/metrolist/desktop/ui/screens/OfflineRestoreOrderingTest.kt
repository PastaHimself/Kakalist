package com.metrolist.desktop.ui.screens

import kotlin.test.Test
import kotlin.test.assertEquals

class OfflineRestoreOrderingTest {
    @Test fun laterPlayOrPauseWinsOverOppositeSavedIntent() {
        for (savedPause in listOf(false, true)) {
            val otherwise = if(savedPause) OfflineRestoreAction.PAUSE else OfflineRestoreAction.PLAY
            assertEquals(otherwise,offlineRestoreAction(7,7,true,4000,4000,!savedPause,savedPause))
            assertEquals(OfflineRestoreAction.FOLLOW_LIVE,offlineRestoreAction(7,8,true,4000,4000,!savedPause,savedPause))
        }
    }
    @Test fun subsequentSeekIsNotUndoneByOldTargetOrStaleStatus() {
        for (issued in listOf(false,true))
            assertEquals(OfflineRestoreAction.FOLLOW_LIVE,offlineRestoreAction(3,4,issued,1200,4000,true,true))
        assertEquals(OfflineRestoreAction.SEEK,offlineRestoreAction(3,3,false,0,4000,true,true))
        assertEquals(OfflineRestoreAction.WAIT,offlineRestoreAction(3,3,true,1000,4000,true,true))
        assertEquals(OfflineRestoreAction.FOLLOW_LIVE,offlineRestoreAction(3,3,true,4000,4000,true,true))
    }
}
