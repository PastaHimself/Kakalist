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

@Composable internal fun RustOfflineLibraryActions(player:PlayerConnection?,dismiss:()->Unit){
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
    DropdownMenuItem(text={Text("Copy WAVs to private library and play")},onClick={pick.launch(arrayOf("audio/wav","audio/x-wav","audio/wave"))})
    DropdownMenuItem(text={Text("Resume private offline session")},onClick={if(player==null)notify(false) else player.openRustOffline(null,0,notify);dismiss()})
}
