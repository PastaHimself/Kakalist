package com.metrolist.android.ui.screens

import android.content.Context
import android.widget.Toast
import java.io.File
import java.io.IOException
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.platform.LocalContext
import com.metrolist.android.playback.PlayerConnection
import com.metrolist.android.playback.RustOfflineCopies
import kotlinx.coroutines.*
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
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

// A closed or replaced dialog must not accumulate concurrent private set reads.
private val relatedRead by lazy { Dispatchers.IO.limitedParallelism(1) }

private fun privateRoot(context: Context): File? = try {
    RustOfflineCopies.root(context)
} catch (_: IOException) {
    null
} catch (_: SecurityException) {
    null
}

/** Explicit, private, read-only browse until a user chooses a specific occurrence. */
@Composable
internal fun RustSavedLibraryDialog(player: PlayerConnection?, dismiss: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var after by remember { mutableStateOf("") }
    var selected by remember { mutableStateOf<String?>(null) }
    var seed by remember { mutableStateOf<Int?>(null) }
    var cards by remember { mutableStateOf<List<RustOfflineSessionNative.Companion.Card>>(emptyList()) }
    var rows by remember { mutableStateOf<List<RustOfflineSessionNative.Companion.Row>>(emptyList()) }
    var picks by remember { mutableStateOf<List<RustOfflineSessionNative.Companion.Pairing>>(emptyList()) }
    var more by remember { mutableStateOf(false) }
    var canPlay by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf(true) }
    var message by remember { mutableStateOf("Loading saved sets…") }
    LaunchedEffect(context, after, selected, seed) {
        busy = true
        rows = emptyList()
        cards = emptyList()
        picks = emptyList()
        canPlay = false
        more = false
        val id = selected
        val source = seed
        val cursor = after
        message = if (source == null) "Loading saved sets…" else "Looking in your other private WAV sets…"
        val root = withContext(Dispatchers.IO) { privateRoot(context) }
        if (root == null) {
            message = "Cannot read private library."
            busy = false
            return@LaunchedEffect
        }
        if (id == null) {
            val page = withContext(Dispatchers.IO) { RustOfflineSessionNative.saved(root, cursor) }
            cards = page?.cards.orEmpty()
            more = page?.more == true
            message = when {
                page == null -> "Cannot read private library."
                cards.isEmpty() -> "No saved sets."
                else -> "Choose a saved set."
            }
        } else {
            if (source == null) {
                val all = withContext(Dispatchers.IO) { RustOfflineSessionNative.rows(root, id) }.orEmpty()
                canPlay = all.isNotEmpty() && all.all { it.ready }
                rows = all
                message = when {
                    all.isEmpty() -> "Saved set unavailable."
                    !canPlay -> "Media missing; this set cannot play."
                    else -> "Play a track, or tap Related to look for tracks you saved with it in other private WAV sets on this device."
                }
            } else {
                val result = runInterruptible(relatedRead) { RustOfflineSessionNative.related(root, id, source) }
                picks = result?.picks.orEmpty()
                message = when {
                    result == null -> "Cannot read this saved set. Try reopening it."
                    picks.isEmpty() -> "No other tracks found with track ${source + 1}."
                    else -> "Saved with track ${source + 1}, outside this set. Choose a track to play in its saved order."
                } + if (result?.partial == true) " Only 64 other sets checked." else ""
            }
        }
        busy = false
    }
    AlertDialog(
        onDismissRequest = dismiss,
        title = { Text(if (seed == null) "Saved offline library" else "Saved together") },
        text = {
            Column {
                Text(message)
                LazyColumn(Modifier.heightIn(max = 340.dp)) {
                    items(cards, key = { it.id }) { card ->
                        TextButton(enabled = !busy, onClick = { busy = true; selected = card.id }) {
                            Text("Set ${card.id.take(10)} · ${card.count} tracks")
                        }
                    }
                    items(picks, key = { it.set + ":" + it.occurrence }) { pick ->
                        TextButton(enabled = !busy && player != null, onClick = {
                            val id = selected ?: return@TextButton
                            val source = seed ?: return@TextButton
                            val connection = player ?: return@TextButton
                            val command = connection.playbackCommandGeneration
                            busy = true
                            scope.launch {
                                val ok = withContext(relatedRead) {
                                    privateRoot(context)?.let { RustOfflineSessionNative.isCurrent(it, id, source, pick) } == true
                                }
                                if (connection.playbackCommandGeneration != command) {
                                    message = "Playback changed. Select again to play."
                                    busy = false
                                } else if (!ok) {
                                    picks = emptyList()
                                    message = "A set changed or media is missing. Go back and try again."
                                    busy = false
                                } else {
                                    connection.openRustOffline("snapshot:" + pick.set, pick.occurrence) { opened ->
                                        if (!scope.isActive) return@openRustOffline
                                        busy = false
                                        if (opened) dismiss()
                                        else message = "Cannot play this saved set. Check private media and playback mode."
                                    }
                                }
                            }
                        }) {
                            val detail = if (pick.support == 1) "1 set" else "${pick.support} distinct sets"
                            Text("Set ${pick.set.take(10)} · track ${pick.occurrence + 1} · together in $detail")
                        }
                    }
                    items(rows, key = { it.occurrence }) { r ->
                        val label = "Track ${r.occurrence + 1}" +
                            (if (r.sameAs != r.occurrence) " · same audio as track ${r.sameAs + 1}" else "") +
                            (if (!r.ready) " · missing" else "")
                        Row {
                            TextButton(
                                enabled = !busy && player != null && canPlay,
                                onClick = {
                                    val id = selected
                                    if (id != null && player != null) {
                                        busy = true
                                        player.openRustOffline("snapshot:" + id, r.occurrence) { ok ->
                                            if (!scope.isActive) return@openRustOffline
                                            busy = false
                                            if (ok) dismiss()
                                            else message = "Cannot open this set. Check private media and playback mode."
                                        }
                                    }
                                },
                            ) { Text(label) }
                            if (seed == null && canPlay && r.sameAs == r.occurrence) {
                                TextButton(enabled = !busy, onClick = { busy = true; seed = r.occurrence }) { Text("Related") }
                            }
                        }
                    }
                }
                if (more && cards.isNotEmpty()) {
                    TextButton(enabled = !busy, onClick = { busy = true; after = cards.last().id }) { Text("Next sets") }
                }
                if (seed != null) {
                    TextButton(enabled = !busy, onClick = { busy = true; seed = null }) { Text("Back to tracks") }
                } else if (selected != null || after.isNotEmpty()) {
                    TextButton(enabled = !busy, onClick = { busy = true; if (selected != null) selected = null else after = "" }) {
                        Text("Back to sets")
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = dismiss) { Text("Close") } },
    )
}
