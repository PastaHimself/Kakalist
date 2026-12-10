package com.metrolist.desktop.ui.screens

import com.metrolist.desktop.state.playback.localPlaybackResource
import com.metrolist.shared.playback.ffmpeg.AudioDecoder
import com.metrolist.shared.youtube.extraction.models.toContentHints
import java.io.ByteArrayOutputStream
import java.net.URI
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.attribute.PosixFilePermissions
import java.util.concurrent.FutureTask
import java.util.concurrent.atomic.AtomicReference
import javax.swing.SwingUtilities
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

class OfflineDeckJourneyTest {
    private fun <T> edt(fn:()->T):T{val t=FutureTask(fn);SwingUtilities.invokeAndWait(t);return t.get()}
    private fun waitFor(f:()->Boolean){val end=System.nanoTime()+8_000_000_000;while(!edt(f)){if(System.nanoTime()>end)error("local Library journey timed out");Thread.sleep(20)}}
    private fun wav(p:Path,amp:Int):ByteArray{
        val samples=ByteBuffer.allocate(8000).order(ByteOrder.LITTLE_ENDIAN);repeat(4000){samples.putShort((if(it%16<8) amp else -amp).toShort())}
        val v=ByteBuffer.allocate(44+samples.capacity()).order(ByteOrder.LITTLE_ENDIAN)
        fun text(s:String){v.put(s.toByteArray(Charsets.US_ASCII))}
        text("RIFF");v.putInt(v.capacity()-8);text("WAVEfmt ");v.putInt(16);v.putShort(1);v.putShort(1);v.putInt(8000);v.putInt(16000);v.putShort(2);v.putShort(16);text("data");v.putInt(samples.capacity());v.put(samples.array())
        Files.write(p,v.array());return samples.array()
    }
    @Test fun importRestartSelectThirdOccurrenceAndDecodeUsingOriginalDesktopPipeline(){
        val bin=System.getenv("KAKALIST_TEST_DECK_BIN");assumeTrue("requires compiled bridge, isolated display and original FFmpeg",bin!=null && !java.awt.GraphicsEnvironment.isHeadless())
        val dir=Files.createTempDirectory("offline-deck-journey");val profile=Files.createDirectory(dir.resolve("profile"),PosixFilePermissions.asFileAttribute(PosixFilePermissions.fromString("rwx------")))
        val audio=Files.createDirectory(dir.resolve("music"));val expected=wav(audio.resolve("a.wav"),1111);wav(audio.resolve("b.wav"),2222)
        val list=audio.resolve("Weekend.m3u8");Files.writeString(list,"#EXTM3U\n#EXTINF:1,One\na.wav\n#EXTINF:1,Two\nb.wav\n#EXTINF:1,One again\na.wav\n")
        val captured=AtomicReference<OfflineDeckQueue>()
        fun open()=edt{OfflineDeckWindow(null,OfflineDeck(CatalogEngine(bin!!,profile.toString())),{list},{captured.set(it)}).also{it.show()}}
        var ui=open()
        try{
            waitFor{ui.status.text=="0 saved playlists"};edt{ui.importButton.doClick()};waitFor{ui.status.text=="1 saved playlists"};edt{ui.window.dispose()}
            Files.delete(list);ui=open();waitFor{ui.choices.model.size==1}
            edt{ui.choices.selectedIndex=0;ui.moveSnapshot.doClick()};waitFor{ui.status.text=="0 saved playlists"}
            edt{ui.window.dispose()};ui=open();waitFor{ui.status.text=="0 saved playlists"}
            edt{ui.showArchived.doClick()};waitFor{ui.status.text=="1 archived playlists"}
            edt{ui.choices.selectedIndex=0;assertFalse(ui.open.isEnabled);ui.moveSnapshot.doClick()};waitFor{ui.status.text=="0 archived playlists"}
            edt{ui.showArchived.doClick()};waitFor{ui.status.text=="1 saved playlists"}
            edt{ui.choices.selectedIndex=0;ui.open.doClick()}
            waitFor{ui.tracks.model.size==3};edt{ui.tracks.selectedIndex=2;ui.start.doClick()};waitFor{captured.get()!=null}
            val q=captured.get();assertEquals(2,q.index);assertEquals(listOf("One","Two","One again"),q.songs.map{it.title});assertEquals(q.songs[0].id,q.songs[2].id);assertNotEquals(q.songs[0].playlistOccurrenceId,q.songs[2].playlistOccurrenceId)
            assertTrue(q.songs.all{it.isLocal && it.endpointParams==null && !it.id.contains(dir.toString())})
            val selected=q.songs[q.index];val resource=requireNotNull(localPlaybackResource(selected.id,selected.toContentHints()))
            assertTrue(resource.headers.isNullOrEmpty());assertEquals(audio.resolve("a.wav").toRealPath(),Path.of(URI(resource.url)))
            val decode=AudioDecoder(Path.of(URI(resource.url)).toString());val pcm=ByteArrayOutputStream()
            try{assertEquals(8000,decode.sampleRate);assertEquals(1,decode.audioChannels);while(true){pcm.write(decode.readPCMFrame()?:break)}}finally{decode.close()}
            assertArrayEquals(expected,pcm.toByteArray())
            Files.delete(audio.resolve("a.wav"));assertNull(localPlaybackResource(selected.id,selected.toContentHints()))
            captured.set(null);edt{ui.start.doClick()};waitFor{ui.status.text.startsWith("Cannot complete")};assertNull(captured.get())
        }finally{edt{ui.window.dispose()};dir.toFile().deleteRecursively()}
    }
    @Test fun explicitCsvMappingSurvivesRestartWithoutSourceAndRejectsUnsafeReplacement(){
        val bin=System.getenv("KAKALIST_TEST_DECK_BIN");assumeTrue(bin!=null && !java.awt.GraphicsEnvironment.isHeadless())
        val dir=Files.createTempDirectory("offline-deck-table");val profile=Files.createDirectory(dir.resolve("profile"),PosixFilePermissions.asFileAttribute(PosixFilePermissions.fromString("rwx------")))
        val media=Files.createDirectory(dir.resolve("media"));val source=media.resolve("Mapped.tsv")
        val m=com.metrolist.shared.playlistimport.CsvColumnMapping(true,1,2,3,0)
        val text="path\ttitle\tartist\talbum\tignored\r\na.wav\t\"Snow\r\n☃\"" + "\" art\"\t芸術家\tDisc 1\tPRIVATE-IGNORED\r\nb.wav\tTwo\tArtist\tDisc 2\tx\r\na.wav\tLast\tArtist\tDisc 3\ty\r\n"
        val parsed=com.metrolist.shared.playlistimport.CsvPlaylist.parse(text)
        val deck=OfflineDeck(CatalogEngine(bin!!,profile.toString()));val ready=java.util.concurrent.atomic.AtomicBoolean(false)
        val queue=AtomicReference<OfflineDeckQueue>()
        fun show()=edt{OfflineDeckWindow(null,deck,play={queue.set(it)},chooseTable={source},mapTable={_,_->if(ready.get())m else null},saveTable={media.resolve("restored.csv")}).also{it.show()}}
        val original=byteArrayOf(0xff.toByte(),0xfe.toByte())+text.toByteArray(Charsets.UTF_16LE)
        Files.write(source,original);wav(media.resolve("a.wav"),1234);wav(media.resolve("b.wav"),3456);wav(dir.resolve("outside.wav"),100)
        var ui=show();try{
            waitFor{ui.status.text=="0 saved playlists"};edt{ui.importTable.doClick()};waitFor{ui.status.text.startsWith("Import cancelled")};assertEquals(0,edt{ui.choices.model.size})
            ready.set(true);edt{ui.importTable.doClick()};waitFor{ui.status.text=="1 saved playlists"}
            val file=Files.list(profile).use{it.filter{p->p.toString().endsWith(".kkl")}.findFirst().get()};val id=file.fileName.toString().removeSuffix(".kkl");val snapshot=Files.readAllBytes(file)
            assertFalse(String(snapshot,Charsets.UTF_8).contains("PRIVATE-IGNORED"));assertArrayEquals(original,Files.readAllBytes(source))
            val preview=deck.call("csv-preview",source.toString())
            for(ref in listOf("https://example.invalid/forbidden.wav","../outside.wav","missing.wav")){
                Files.writeString(source,"path,title,artist,album\n$ref,No,No,No\n")
                assertThrows(Exception::class.java){deck.table(source,preview,m)}
                assertThrows(Exception::class.java){deck.table(source,deck.call("csv-preview",source.toString()),m)}
                assertArrayEquals(snapshot,Files.readAllBytes(file))
            }
            edt{ui.window.dispose()};Files.delete(source);ui=show();waitFor{ui.choices.model.size==1}
            edt{ui.choices.selectedIndex=0;ui.open.doClick()};waitFor{ui.tracks.model.size==3}
            edt{ui.tracks.selectedIndex=2;ui.start.doClick()};waitFor{queue.get()!=null}
            edt{ui.exportTable.doClick()};waitFor{ui.status.text.startsWith("Saved spreadsheet-safe CSV")};val csv=media.resolve("restored.csv");assertTrue(Files.readString(csv).contains("text:芸術家"));assertFalse(Files.readString(csv).contains("PRIVATE-IGNORED"))
            edt{ui.exportTable.doClick()};waitFor{ui.status.text.startsWith("Cannot complete")}
            val q=queue.get();assertEquals(2,q.index);assertEquals(parsed.rows.drop(1).map{it[1]},q.songs.map{it.title})
            assertEquals("芸術家",q.songs[0].artists.single().name);assertEquals("Disc 1",q.songs[0].album?.name)
            assertEquals(q.songs[0].id,q.songs[2].id);assertNotEquals(q.songs[0].playlistOccurrenceId,q.songs[2].playlistOccurrenceId)
            assertThrows(Exception::class.java){deck.call("import",source.toString())}
        }finally{edt{ui.window.dispose()};dir.toFile().deleteRecursively()}
    }
    @Test fun rejectsRemoteEscapeAndDisguisedManifestAndKeepsPreviousSnapshot(){
        val bin=System.getenv("KAKALIST_TEST_DECK_BIN");assumeTrue(bin!=null)
        val dir=Files.createTempDirectory("offline-deck-policy");val profile=Files.createDirectory(dir.resolve("profile"),PosixFilePermissions.asFileAttribute(PosixFilePermissions.fromString("rwx------")))
        try{
            val media=Files.createDirectory(dir.resolve("audio"));wav(dir.resolve("outside.wav"),100)
            Files.writeString(media.resolve("looks-like.wav"),"#EXTM3U\nhttps://example.invalid/private\n")
            val src=media.resolve("inputs.m3u");Files.writeString(src,"https://example.invalid/forbidden\n../outside.wav\nlooks-like.wav\nmissing.wav\n")
            val e=OfflineDeck(CatalogEngine(bin!!,profile.toString()));val saved=e.call("import",src.toString());val id=saved["id"].toString().trim('"')
            assertFalse(e.call("tracks",id).toString().contains("\"available\":true"))
            assertThrows(Exception::class.java){e.queue(id,0)}
            Files.writeString(src,"");assertThrows(Exception::class.java){e.call("import",src.toString())}
            assertEquals(4,kotlinx.serialization.json.Json.parseToJsonElement(e.call("tracks",id).getValue("rows").toString()).let{(it as kotlinx.serialization.json.JsonArray).size})
        }finally{dir.toFile().deleteRecursively()}
    }
}
