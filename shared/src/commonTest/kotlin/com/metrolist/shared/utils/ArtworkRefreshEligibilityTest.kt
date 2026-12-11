package com.metrolist.shared.utils

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals

class ArtworkRefreshEligibilityTest {
    @Test fun equivalentRefreshDecisionsAcrossSizesConnectivityAndProvenance() = runTest {
        for (w in listOf(0,64,256,512,2400)) for (h in listOf(0,128,256,512))
            for (requested in listOf(0,128,256,512,3000)) for (connected in listOf(false,true))
                for (network in listOf(false,true)) for (resizable in listOf(false,true)) for (verified in listOf(false,true)) {
                    var checks = 0
                    val eligible = connected && !network && w > 0 && h > 0 &&
                        maxOf(w,h) < requested.coerceAtMost(MAX_ARTWORK_SIZE_PX) && resizable
                    assertEquals(eligible && !verified, artworkNeedsSourceRefresh(w,h,requested,connected,network,{resizable},{checks++;verified}))
                    assertEquals(if (eligible) 1 else 0, checks)
                }
    }
    @Test fun feedWarmRevisitDoesNotReadSourceMetadataForAdequateCovers() = runTest {
        var urlChecks=0
        var metadataReads=0
        repeat(96) {
            assertEquals(false, artworkNeedsSourceRefresh(256,256,256,true,false,{urlChecks++;true},{metadataReads++;true}))
        }
        assertEquals(0,urlChecks)
        assertEquals(0,metadataReads)
    }
}
