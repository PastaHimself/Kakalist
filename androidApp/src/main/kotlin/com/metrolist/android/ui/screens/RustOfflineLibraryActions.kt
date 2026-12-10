package com.metrolist.android.ui.screens

import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.platform.LocalContext
import com.metrolist.android.playback.PlayerConnection
import com.metrolist.android.playback.RustOfflineCopies
import kotlinx.coroutines.*
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.metrolist.shared.playlistimport.RustOfflineSessionNative

@Composable internal fun RustOfflineLibraryActions(player:PlayerConnection?,browse:()->Unit,dismiss:()->Unit){
    if(!com.metrolist.android.BuildConfig.RUST_QUEUE_JNI)return
    val context=LocalContext.current;val scope=rememberCoroutineScope()
    val notify:(Boolean)->Unit={ok->Toast.makeText(context,if(ok)"Offline session ready" else "Session unavailable; check local media and playback mode",Toast.LENGTH_SHORT).show()}
    val pick=rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()){uris->
        if(uris.isNotEmpty())scope.launch{
            val id=runCatching{withContext(Dispatchers.IO){RustOfflineCopies.import(context,uris)}}.getOrNull()
            if(id==null||player==null)notify(false) else player.openRustOffline(id,0,notify)
            dismiss()
        }
    }
    DropdownMenuItem(text={Text("Browse saved offline sets")},onClick=browse)
    DropdownMenuItem(text={Text("Copy WAVs to private library and play")},onClick={pick.launch(arrayOf("audio/wav","audio/x-wav","audio/wave"))})
    DropdownMenuItem(text={Text("Resume private offline session")},onClick={if(player==null)notify(false) else player.openRustOffline(null,0,notify);dismiss()})
}

/** Explicit, private, read-only browse until a user chooses a specific occurrence. */
@Composable internal fun RustSavedLibraryDialog(player:PlayerConnection?,dismiss:()->Unit){
    val root=RustOfflineCopies.root(LocalContext.current)
    var after by remember { mutableStateOf("") }
    var selected by remember { mutableStateOf<String?>(null) }
    var cards by remember { mutableStateOf<List<RustOfflineSessionNative.Companion.Card>>(emptyList()) }
    var rows by remember { mutableStateOf<List<RustOfflineSessionNative.Companion.Row>>(emptyList()) }
    var more by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf("Loading saved sets…") }
    LaunchedEffect(root,after,selected){
        busy=true;rows=emptyList();cards=emptyList();more=false
        val id=selected
        if(id==null){
            val page=withContext(Dispatchers.IO){RustOfflineSessionNative.saved(root,after)}
            cards=page?.cards.orEmpty();more=page?.more==true
            message=when{page==null->"Cannot read private library.";cards.isEmpty()->"No saved sets.";else->"Choose a saved set."}
        }else{
            rows=withContext(Dispatchers.IO){RustOfflineSessionNative.rows(root,id)}.orEmpty()
            message=when{rows.isEmpty()->"Saved set unavailable.";rows.any{!it.ready}->"Media missing; this set cannot play.";else->"Choose the occurrence to play."}
        }
        busy=false
    }
    AlertDialog(onDismissRequest=dismiss,title={Text("Saved offline library")},text={
        Column{
            Text(message)
            LazyColumn(Modifier.heightIn(max=340.dp)){
                items(cards,key={it.id}){card->TextButton(onClick={selected=card.id}){Text("Set ${card.id.take(10)} · ${card.count} tracks")}}
                items(rows,key={it.occurrence}){r->
                    val label="Track ${r.occurrence+1}"+(if(r.sameAs!=r.occurrence)" · same audio as track ${r.sameAs+1}" else "")+(if(!r.ready)" · missing" else "")
                    TextButton(enabled=!busy&&player!=null&&rows.all{it.ready},onClick={
                        val id=selected
                        if(id!=null&&player!=null){busy=true;player.openRustOffline("snapshot:"+id,r.occurrence){ok->
                            busy=false;if(ok)dismiss() else message="Cannot open this set. Check private media and playback mode."
                        }}
                    }){Text(label)}
                }
            }
            if(more&&cards.isNotEmpty())TextButton(onClick={after=cards.last().id}){Text("Next sets")}
            if(selected!=null||after.isNotEmpty())TextButton(onClick={if(selected!=null)selected=null else after=""}){Text("Back to sets")}
        }
    },confirmButton={TextButton(onClick=dismiss){Text("Close")}})
}
