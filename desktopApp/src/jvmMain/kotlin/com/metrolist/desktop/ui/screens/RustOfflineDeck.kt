package com.metrolist.desktop.ui.screens

import androidx.compose.material3.*
import androidx.compose.runtime.*
import com.metrolist.desktop.state.playback.LyricsState
import com.metrolist.shared.model.LyricsEntry
import com.metrolist.desktop.state.playback.PlayerState
import com.metrolist.shared.playlistimport.CsvColumnMapping
import com.metrolist.shared.playlistimport.CsvPlaylist
import com.metrolist.shared.model.AlbumTiny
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
    private val captions=linkedMapOf<String,List<LyricsEntry>>()
    @Synchronized fun attach(id:String,lines:List<LyricsEntry>){
        require(entries.containsKey(id) && lines.size in 1..1024 && lines.sumOf{it.text.length}<=65536)
        captions.remove(id);captions[id]=lines.toList()
        while(captions.size>16)captions.remove(captions.keys.first())
    }
    @Synchronized fun lyrics(id:String)=captions[id].orEmpty()
    fun id(path:Path):String="local_rust_deck_"+java.util.HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(path.toString().toByteArray(Charsets.UTF_8)))
    @Synchronized fun register(files:Map<String,Path>){for((key,v) in files){entries.remove(key);entries[key]=v};while(entries.size>2048)entries.remove(entries.keys.first())}
    @Synchronized fun uri(id:String):String?=entries[id]?.takeIf{p->runCatching{p==p.toRealPath() && Files.isRegularFile(p,LinkOption.NOFOLLOW_LINKS)}.getOrElse{false}}?.toUri()?.toString()
}
internal class OfflineDeck(val engine:CatalogEngine) {
    fun call(op:String,value:String="")=engine.call("bridge-offline-deck-v1",buildJsonObject{put("v",1);put("op",op);put("value",value)})
    fun table(path:Path,preview:JsonObject,m:CsvColumnMapping):JsonObject {
        require(m.url>=0 && m.isValid(preview.getValue("columns").jsonPrimitive.int))
        return call("csv-import",buildJsonObject{put("path",path.toString());put("hash",preview.getValue("hash").jsonPrimitive.content);put("header",m.hasHeader);put("url",m.url);put("title",m.title);put("artist",m.artist);put("album",m.album)}.toString())
    }
    fun queue(snapshot:String,index:Int,fingerprint:String?=null):OfflineDeckQueue {
        val obj=call("queue",snapshot)
        require(obj.getValue("id").jsonPrimitive.content==snapshot)
        if(fingerprint!=null)require(obj.getValue("fingerprint").jsonPrimitive.content==fingerprint)
        val rows=obj.getValue("rows").jsonArray;require(rows.size in 1..512 && index in rows.indices)
        val files=mutableMapOf<String,Path>()
        val songs=rows.mapIndexed{i,v->
            val r=v.jsonObject;require(r.getValue("ordinal").jsonPrimitive.int==i && r.getValue("available").jsonPrimitive.boolean)
            val path=Path.of(r.getValue("path").jsonPrimitive.content);require(path.isAbsolute && path==path.toRealPath() && Files.isRegularFile(path,LinkOption.NOFOLLOW_LINKS))
            val id=OfflineDeckFiles.id(path);files[id]=path
            val artist=r.getValue("artist").jsonPrimitive.content
            SongItem(id,r.getValue("title").jsonPrimitive.content,null,if(artist.isBlank()) emptyList() else listOf(ArtistTiny(null,artist)),r["album"]?.jsonPrimitive?.content?.takeIf{it.isNotEmpty()}?.let{AlbumTiny(null,it)},isLocal=true,playlistOccurrenceId="deck:$snapshot:$i",queueSourceTitle=obj.getValue("name").jsonPrimitive.content)
        }
        OfflineDeckFiles.register(files)
        return OfflineDeckQueue(songs,index)
    }
}
internal object OfflineDeckLaunch { val requested=java.util.concurrent.atomic.AtomicBoolean(false) }
@Composable
internal fun RustOfflineDeckEntry(){
    val engine=remember {
        val b=System.getenv("KAKALIST_RUST_OFFLINE_DECK_BIN");val d=System.getenv("KAKALIST_RUST_CATALOG_DIR")
        if(b.isNullOrBlank()||d.isNullOrBlank())null else OfflineDeck(CatalogEngine(b,d))
    }?:return
    val open:()->Unit={SwingUtilities.invokeLater{
        OfflineDeckWindow(java.awt.KeyboardFocusManager.getCurrentKeyboardFocusManager().activeWindow,engine).show()
    }}
    LaunchedEffect(Unit){if(OfflineDeckLaunch.requested.getAndSet(false))open()}
    TextButton(onClick=open){Text("Local playlists (Rust)")}
}
private fun mapLocalColumns(owner:Window,preview:JsonObject):CsvColumnMapping? {
    val rows=preview.getValue("rows").jsonArray.map{it.jsonArray.map{cell->cell.jsonPrimitive.content}}
    val count=preview.getValue("columns").jsonPrimitive.int
    if(count !in 1..64 || rows.isEmpty())return null
    val safe=rows.first()==listOf("path","title","artist","album").map{"$it [Kakalist text v1]"}
    val guess=if(safe)CsvColumnMapping(true,1,2,3,0) else CsvPlaylist(rows).guessMapping()
    val labels=arrayOf("Not mapped",*(1..count).map{"Column "+it}.toTypedArray())
    val pane=JPanel().apply{layout=BoxLayout(this,BoxLayout.Y_AXIS)}
    val sample=JTextArea(rows.joinToString("\n"){row->row.joinToString(" | ")} ,5,55).apply{isEditable=false}
    pane.add(JScrollPane(sample))
    val header=JCheckBox("First row is a header",guess.hasHeader);pane.add(header)
    fun box(name:String,initial:Int):JComboBox<String>{val select=JComboBox(labels);select.selectedIndex=initial+1;pane.add(JPanel().apply{add(JLabel(name));add(select)});return select}
    val path=box("Local media path (required)",guess.url.takeIf{it>=0}?:rows.first().indexOfFirst{it.trim().lowercase() in setOf("path","file","filename","file path")})
    val t=box("Title",guess.title);val a=box("Artist",guess.artist);val album=box("Album",guess.album)
    while(JOptionPane.showConfirmDialog(owner,pane,"Map local CSV/TSV",JOptionPane.OK_CANCEL_OPTION,JOptionPane.PLAIN_MESSAGE)==JOptionPane.OK_OPTION){
        val m=CsvColumnMapping(header.isSelected,t.selectedIndex-1,a.selectedIndex-1,album.selectedIndex-1,path.selectedIndex-1)
        if(m.url>=0&&m.isValid(count))return m
        JOptionPane.showMessageDialog(owner,"Choose a local path and use different columns for each field.")
    };return null
}
internal class OfflineDeckWindow(
    owner:Window?,private val deck:OfflineDeck,
    private val choose: (Window)->Path?={w->JFileChooser().run{fileFilter=FileNameExtensionFilter("M3U playlists","m3u","m3u8");if(showOpenDialog(w)==JFileChooser.APPROVE_OPTION)selectedFile.toPath() else null}},
    private val play:(OfflineDeckQueue)->Unit={q->
        check(!PlayerState.keepsCanonicalMedia() && !PlayerState.castManager.state.value.isConnected){"Switch to local playback first"}
        PlayerState.playTrack(q.songs[q.index],q.songs,songsOnly=true,shuffleModeEnabled=false,startIndex=q.index,startPlayingOverride=true)
    },
    private val chooseLyrics:(Window)->Path?={w->JFileChooser().run{fileFilter=FileNameExtensionFilter("Timed lyrics","lrc");if(showOpenDialog(w)==JFileChooser.APPROVE_OPTION)selectedFile.toPath() else null}},
    private val chooseTable:(Window)->Path?={w->JFileChooser().run{fileFilter=FileNameExtensionFilter("Local CSV/TSV playlists","csv","tsv");if(showOpenDialog(w)==JFileChooser.APPROVE_OPTION)selectedFile.toPath() else null}},
    private val mapTable:(Window,JsonObject)->CsvColumnMapping?=::mapLocalColumns,
    private val saveTable:(Window)->Path?={w->JFileChooser().run{dialogTitle="Save new CSV beside original playlist";fileFilter=FileNameExtensionFilter("Spreadsheet-safe CSV","csv");if(showSaveDialog(w)==JFileChooser.APPROVE_OPTION)selectedFile.toPath() else null}},
){
    val exportTable=JButton("Export safe CSV")
    val importTable=JButton("Import CSV/TSV")
    val window=JDialog(owner,"Local playlists")
    val choices=JList<String>();val tracks=JList<String>();val status=JLabel("Opening library…")
    val attachLyrics=JButton("Attach lyrics (.lrc)");val importButton=JButton("Import M3U");val open=JButton("Open playlist");val start=JButton("Play selected track")
    val rememberPlayback=JCheckBox("Save listening position (Rust)",false)
    val resumeSaved=JButton("Resume saved")
    val showArchived=JToggleButton("Archived playlists")
    val moveSnapshot=JButton("Archive selected")
    private var active:DesktopOfflineSession?=null
    private val work=Executors.newSingleThreadExecutor{r->Thread(r,"local-playlist-library").apply{isDaemon=true}}
    private var task:Future<*>?=null;private var generation=0;private var ids=emptyList<String>();private var snapshot:String?=null
    init{
        check(SwingUtilities.isEventDispatchThread());window.defaultCloseOperation=WindowConstants.DISPOSE_ON_CLOSE
        for(l in listOf(choices,tracks)){l.selectionMode=ListSelectionModel.SINGLE_SELECTION;l.cellRenderer=DefaultListCellRenderer().apply{putClientProperty("html.disable",true)}}
        val controls=JPanel();listOf(importButton,open,start,attachLyrics,rememberPlayback,resumeSaved).forEach(controls::add);val heading=JPanel(BorderLayout());heading.add(status,BorderLayout.CENTER)
        val management=JPanel();management.add(importTable);management.add(exportTable);management.add(showArchived);management.add(moveSnapshot);heading.add(management,BorderLayout.EAST)
        window.add(heading,BorderLayout.NORTH)
        window.add(JSplitPane(JSplitPane.HORIZONTAL_SPLIT,JScrollPane(choices),JScrollPane(tracks)),BorderLayout.CENTER);window.add(controls,BorderLayout.SOUTH)
        window.setSize(980,360);window.setLocationRelativeTo(owner)
        choices.addListSelectionListener{
            val selected=choices.selectedIndex in ids.indices
            open.isEnabled=selected&&!showArchived.isSelected;exportTable.isEnabled=open.isEnabled;moveSnapshot.isEnabled=selected
        }
        showArchived.addActionListener{refresh()}
        moveSnapshot.addActionListener{
            val id=ids.getOrNull(choices.selectedIndex)?:return@addActionListener
            val archived=showArchived.isSelected
            run({deck.call(if(archived)"restore" else "archive",id);deck.call(if(archived)"archived" else "list")}){showList(it)}
        }
        tracks.addListSelectionListener{start.isEnabled=snapshot!=null && tracks.selectedIndex>=0;attachLyrics.isEnabled=start.isEnabled}
        importButton.addActionListener {val path=choose(window)?:return@addActionListener;showArchived.isSelected=false;run({deck.call("import",path.toAbsolutePath().toString());deck.call("list")}){showList(it)}}
        exportTable.addActionListener{
            val id=ids.getOrNull(choices.selectedIndex)?:return@addActionListener
            val dest=saveTable(window)?.toAbsolutePath()?:return@addActionListener
            run({deck.call("csv-export",buildJsonObject{put("id",id);put("path",dest.toString())}.toString())}){status.text="Saved spreadsheet-safe CSV; original unchanged."}
        }
        importTable.addActionListener {
            val path=chooseTable(window)?.toAbsolutePath()?:return@addActionListener
            run({deck.call("csv-preview",path.toString())}){preview->
                val mapping=mapTable(window,preview)
                if(mapping==null){status.text="Import cancelled; library unchanged."}
                else {showArchived.isSelected=false;run({deck.table(path,preview,mapping);deck.call("list")}){showList(it)}}
            }
        }
        open.addActionListener {val id=ids.getOrNull(choices.selectedIndex)?:return@addActionListener;run({deck.call("tracks",id)}){obj->
            val data=obj.getValue("rows").jsonArray;snapshot=id;tracks.setListData(data.map{r->val v=r.jsonObject;v.getValue("title").jsonPrimitive.content+if(v.getValue("available").jsonPrimitive.boolean)"" else " (unavailable)"}.toTypedArray());status.text="${data.size} tracks"
        }}
        attachLyrics.addActionListener {
            val id=snapshot?:return@addActionListener
            val i=tracks.selectedIndex;if(i<0)return@addActionListener
            val path=chooseLyrics(window)?:return@addActionListener
            run({
                val song=deck.queue(id,i).songs[i]
                val rows=deck.call("lyrics",path.toAbsolutePath().toString()).getValue("rows").jsonArray
                val lines=rows.map{val pair=it.jsonArray;require(pair.size==2);LyricsEntry(pair[0].jsonPrimitive.long,pair[1].jsonPrimitive.content)}
                require(lines.all{it.time>=0} && lines.zipWithNext().all{it.first.time<=it.second.time})
                song to lines
            }){(song,lines)->OfflineDeckFiles.attach(song.id,lines)
                if(PlayerState.currentTrack?.id==song.id)LyricsState.fetchLyrics(song)
                status.text="Timed lyrics attached for this session"
            }
        }
        resumeSaved.addActionListener { rememberPlayback.isSelected=true;session("restore") }
        rememberPlayback.addActionListener {if(!rememberPlayback.isSelected){active?.close();active=null}}
        start.addActionListener {val id=snapshot?:return@addActionListener;val index=tracks.selectedIndex;if(index<0)return@addActionListener
            if(rememberPlayback.isSelected){session("start $id $index");return@addActionListener}
            run({deck.queue(id,index)}){q->play(q);status.text="Playing track ${q.index+1} of ${q.songs.size}"} }
        window.addWindowListener(object:WindowAdapter(){override fun windowClosed(e:WindowEvent?){generation++;active?.close();task?.cancel(true);work.shutdownNow()}})
    }
    private fun session(command:String){
        active?.close();active=null
        val token=++generation
        task?.cancel(true);status.text="Opening saved session…"
        task=work.submit {
            val result=runCatching{DesktopOfflineSession(deck,command)}
            SwingUtilities.invokeLater {
                val session=result.getOrNull()
                if(token!=generation || !window.isDisplayable){session?.close();return@invokeLater}
                if(session==null){status.text="Saved session unavailable; no playback started.";return@invokeLater}
                try{session.connect{if(active===session)status.text="Saved session ended; original library unchanged."};active=session;status.text="Rust session: track ${session.index+1} of ${session.count}"}
                catch(e:Exception){session.close();status.text="Switch to local playback first."}
            }
        }
    }
    fun show(){window.isVisible=true;refresh()}
    private fun refresh(){val op=if(showArchived.isSelected)"archived" else "list";run({deck.call(op)}){showList(it)}}
    private fun showList(obj:JsonObject){
        val rows=obj.getValue("rows").jsonArray;ids=rows.map{it.jsonArray[0].jsonPrimitive.content};choices.setListData(rows.map{it.jsonArray[1].jsonPrimitive.content}.toTypedArray())
        snapshot=null;tracks.setListData(emptyArray<String>());moveSnapshot.text=if(showArchived.isSelected)"Restore selected" else "Archive selected";status.text="${ids.size} "+(if(showArchived.isSelected)"archived playlists" else "saved playlists")+if(obj.getValue("warnings").jsonPrimitive.int>0)" (some snapshots unreadable)" else ""
    }
    private fun <T> run(load:()->T,show:(T)->Unit){
        val token=++generation;task?.cancel(true);status.text="Loading…";start.isEnabled=false;attachLyrics.isEnabled=false;open.isEnabled=false;importButton.isEnabled=false;importTable.isEnabled=false;exportTable.isEnabled=false;showArchived.isEnabled=false;moveSnapshot.isEnabled=false
        task=work.submit{val result=runCatching(load);SwingUtilities.invokeLater{
            if(token!=generation||!window.isDisplayable)return@invokeLater
            if(result.mapCatching(show).isFailure)status.text="Cannot complete this action. Check local files, conflicting snapshots, or close the saved playback session."
            if(token!=generation)return@invokeLater
            importButton.isEnabled=true;importTable.isEnabled=true;showArchived.isEnabled=true;moveSnapshot.isEnabled=choices.selectedIndex in ids.indices;open.isEnabled=moveSnapshot.isEnabled&&!showArchived.isSelected;exportTable.isEnabled=open.isEnabled;start.isEnabled=snapshot!=null && tracks.selectedIndex>=0;attachLyrics.isEnabled=start.isEnabled
        }}
    }
}
