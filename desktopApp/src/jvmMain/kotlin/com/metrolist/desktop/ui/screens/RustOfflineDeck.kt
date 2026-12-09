package com.metrolist.desktop.ui.screens

import androidx.compose.material3.*
import androidx.compose.runtime.*
import com.metrolist.desktop.state.playback.PlayerState
import com.metrolist.shared.model.ArtistTiny
import com.metrolist.shared.model.SongItem
import java.awt.BorderLayout
import java.awt.Window
import java.awt.event.WindowAdapter
import java.awt.event.WindowEvent
import java.nio.file.Files
import java.nio.file.LinkOption
import java.nio.file.Path
import java.security.MessageDigest
import java.util.concurrent.Executors
import java.util.concurrent.Future
import javax.swing.*
import javax.swing.filechooser.FileNameExtensionFilter
import kotlinx.serialization.json.*

internal data class OfflineDeckQueue(val songs:List<SongItem>,val index:Int)
/** Local paths are never put in a SongItem/queue/session/remote command or serialized into history. */
internal object OfflineDeckFiles {
    private val entries=linkedMapOf<String,Path>()
    fun id(path:Path):String="local_rust_deck_"+java.util.HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(path.toString().toByteArray(Charsets.UTF_8)))
    @Synchronized fun register(files:Map<String,Path>){for((key,v) in files){entries.remove(key);entries[key]=v};while(entries.size>2048)entries.remove(entries.keys.first())}
    @Synchronized fun uri(id:String):String?=entries[id]?.takeIf{p->runCatching{p==p.toRealPath() && Files.isRegularFile(p,LinkOption.NOFOLLOW_LINKS)}.getOrElse{false}}?.toUri()?.toString()
}
internal class OfflineDeck(val engine:CatalogEngine) {
    fun call(op:String,value:String="")=engine.call("bridge-offline-deck-v1",buildJsonObject{put("v",1);put("op",op);put("value",value)})
    fun queue(snapshot:String,index:Int):OfflineDeckQueue {
        val obj=call("queue",snapshot)
        require(obj.getValue("id").jsonPrimitive.content==snapshot)
        val rows=obj.getValue("rows").jsonArray;require(rows.size in 1..512 && index in rows.indices)
        val files=mutableMapOf<String,Path>()
        val songs=rows.mapIndexed{i,v->
            val r=v.jsonObject;require(r.getValue("ordinal").jsonPrimitive.int==i && r.getValue("available").jsonPrimitive.boolean)
            val path=Path.of(r.getValue("path").jsonPrimitive.content);require(path.isAbsolute && path==path.toRealPath() && Files.isRegularFile(path,LinkOption.NOFOLLOW_LINKS))
            val id=OfflineDeckFiles.id(path);files[id]=path
            val artist=r.getValue("artist").jsonPrimitive.content
            SongItem(id,r.getValue("title").jsonPrimitive.content,null,if(artist.isBlank()) emptyList() else listOf(ArtistTiny(null,artist)),null,isLocal=true,playlistOccurrenceId="deck:$snapshot:$i",queueSourceTitle=obj.getValue("name").jsonPrimitive.content)
        }
        OfflineDeckFiles.register(files)
        return OfflineDeckQueue(songs,index)
    }
}
@Composable
internal fun RustOfflineDeckEntry(){
    val engine=remember {
        val b=System.getenv("KAKALIST_RUST_OFFLINE_DECK_BIN");val d=System.getenv("KAKALIST_RUST_CATALOG_DIR")
        if(b.isNullOrBlank()||d.isNullOrBlank())null else OfflineDeck(CatalogEngine(b,d))
    }?:return
    TextButton(onClick={SwingUtilities.invokeLater{
        OfflineDeckWindow(java.awt.KeyboardFocusManager.getCurrentKeyboardFocusManager().activeWindow,engine).show()
    }}){Text("Local playlists (Rust)")}
}
internal class OfflineDeckWindow(
    owner:Window?,private val deck:OfflineDeck,
    private val choose: (Window)->Path?={w->JFileChooser().run{fileFilter=FileNameExtensionFilter("M3U playlists","m3u","m3u8");if(showOpenDialog(w)==JFileChooser.APPROVE_OPTION)selectedFile.toPath() else null}},
    private val play:(OfflineDeckQueue)->Unit={q->
        check(!PlayerState.keepsCanonicalMedia() && !PlayerState.castManager.state.value.isConnected){"Switch to local playback first"}
        PlayerState.playTrack(q.songs[q.index],q.songs,songsOnly=true,shuffleModeEnabled=false,startIndex=q.index,startPlayingOverride=true)
    }
){
    val window=JDialog(owner,"Local playlists")
    val choices=JList<String>();val tracks=JList<String>();val status=JLabel("Opening library…")
    val importButton=JButton("Import M3U");val open=JButton("Open playlist");val start=JButton("Play selected track")
    private val work=Executors.newSingleThreadExecutor{r->Thread(r,"local-playlist-library").apply{isDaemon=true}}
    private var task:Future<*>?=null;private var generation=0;private var ids=emptyList<String>();private var snapshot:String?=null
    init{
        check(SwingUtilities.isEventDispatchThread());window.defaultCloseOperation=WindowConstants.DISPOSE_ON_CLOSE
        for(l in listOf(choices,tracks)){l.selectionMode=ListSelectionModel.SINGLE_SELECTION;l.cellRenderer=DefaultListCellRenderer().apply{putClientProperty("html.disable",true)}}
        val controls=JPanel();listOf(importButton,open,start).forEach(controls::add);window.add(status,BorderLayout.NORTH)
        window.add(JSplitPane(JSplitPane.HORIZONTAL_SPLIT,JScrollPane(choices),JScrollPane(tracks)),BorderLayout.CENTER);window.add(controls,BorderLayout.SOUTH)
        window.setSize(650,360);window.setLocationRelativeTo(owner)
        choices.addListSelectionListener{open.isEnabled=choices.selectedIndex in ids.indices}
        tracks.addListSelectionListener{start.isEnabled=snapshot!=null && tracks.selectedIndex>=0}
        importButton.addActionListener {val path=choose(window)?:return@addActionListener;run({deck.call("import",path.toAbsolutePath().toString());deck.call("list")}){showList(it)}}
        open.addActionListener {val id=ids.getOrNull(choices.selectedIndex)?:return@addActionListener;run({deck.call("tracks",id)}){obj->
            val data=obj.getValue("rows").jsonArray;snapshot=id;tracks.setListData(data.map{r->val v=r.jsonObject;v.getValue("title").jsonPrimitive.content+if(v.getValue("available").jsonPrimitive.boolean)"" else " (unavailable)"}.toTypedArray());status.text="${data.size} tracks"
        }}
        start.addActionListener {val id=snapshot?:return@addActionListener;val index=tracks.selectedIndex;if(index<0)return@addActionListener
            run({deck.queue(id,index)}){q->play(q);status.text="Playing track ${q.index+1} of ${q.songs.size}"} }
        window.addWindowListener(object:WindowAdapter(){override fun windowClosed(e:WindowEvent?){generation++;task?.cancel(true);work.shutdownNow()}})
    }
    fun show(){window.isVisible=true;run({deck.call("list")}){showList(it)}}
    private fun showList(obj:JsonObject){
        val rows=obj.getValue("rows").jsonArray;ids=rows.map{it.jsonArray[0].jsonPrimitive.content};choices.setListData(rows.map{it.jsonArray[1].jsonPrimitive.content}.toTypedArray())
        snapshot=null;tracks.setListData(emptyArray<String>());status.text="${ids.size} saved playlists"+if(obj.getValue("warnings").jsonPrimitive.int>0)" (some snapshots unreadable)" else ""
    }
    private fun <T> run(load:()->T,show:(T)->Unit){
        val token=++generation;task?.cancel(true);status.text="Loading…";start.isEnabled=false;open.isEnabled=false;importButton.isEnabled=false
        task=work.submit{val result=runCatching(load);SwingUtilities.invokeLater{
            if(token!=generation||!window.isDisplayable)return@invokeLater
            if(result.mapCatching(show).isFailure)status.text="Cannot complete this action. Check local audio files and playback mode."
            importButton.isEnabled=true;open.isEnabled=choices.selectedIndex in ids.indices;start.isEnabled=snapshot!=null && tracks.selectedIndex>=0
        }}
    }
}
