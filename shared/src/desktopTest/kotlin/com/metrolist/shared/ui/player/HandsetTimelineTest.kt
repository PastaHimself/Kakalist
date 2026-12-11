@file:Suppress("DEPRECATION","DEPRECATION_ERROR")
package com.metrolist.shared.ui.player
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.*
import androidx.compose.material3.*
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import java.io.File
import kotlin.test.*
@OptIn(ExperimentalComposeUiApi::class)
class HandsetTimelineTest {
 @Test fun unknownFailureLiveAndNormalRenderDistinctStates() {
    val note=mutableStateOf<String?>(null);val live=mutableStateOf(false);val duration=mutableStateOf(0L)
    val scene=ImageComposeScene(320,130,Density(1f,1.3f),LayoutDirection.Ltr){
        MaterialTheme{Box(Modifier.fillMaxSize().background(Color(0xff16191a))){HandsetTimeline(true,duration.value,live.value,note.value,Color.White){Text("Actual seek slot")}}}
    }
    try {
        fun texts():List<String>{scene.render().close();fun all(n:SemanticsNode):List<SemanticsNode> = listOf(n)+n.children.flatMap(::all)
            return scene.semanticsOwners.flatMap{all(it.rootSemanticsNode)}.flatMap{n->n.config.getOrNull(SemanticsProperties.Text)?.map{it.text}.orEmpty()}}
        assertTrue(texts().isEmpty());duration.value=30000;assertTrue("Actual seek slot" in texts())
        note.value="This track could not play.";assertEquals(listOf(note.value),texts())
        System.getenv("KAKALIST_HOME_PROOF")?.let{dir->scene.render().use{im->im.encodeToData()!!.use{File(dir,"actual-failure-slot.png").apply{parentFile.mkdirs();writeBytes(it.bytes)}}}}
        duration.value=0;note.value=null;live.value=true;assertTrue("Actual seek slot" in texts())
    }finally{scene.close()}
 }
}
