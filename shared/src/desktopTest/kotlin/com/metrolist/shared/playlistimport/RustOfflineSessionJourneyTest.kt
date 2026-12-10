package com.metrolist.shared.playlistimport

import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.file.Files
import java.nio.file.attribute.PosixFilePermissions
import kotlin.test.*
import org.junit.Assume.assumeTrue

class RustOfflineSessionJourneyTest{
    @Test fun exactOccurrenceAcrossNativeHandleRestartAndIsolation(){
        val lib=System.getenv("KAKALIST_TEST_PLAYLIST_JNI");assumeTrue(!lib.isNullOrBlank())
        val tmp=Files.createTempDirectory("offline-jni-").toFile()
        try{
            val root=tmp.resolve("kakalist-offline-v1");Files.createDirectory(root.toPath(),PosixFilePermissions.asFileAttribute(PosixFilePermissions.fromString("rwx------")))
            val media=root.resolve("media").apply{mkdir()};val name="a".repeat(64)+".wav"
            val wave=ByteBuffer.allocate(44).order(ByteOrder.LITTLE_ENDIAN).put("RIFF".toByteArray()).putInt(36).put("WAVE".toByteArray()).array();media.resolve(name).writeBytes(wave)
            val m="b".repeat(32)+".m3u";media.resolve(m).writeText("$name\n$name\n$name\n")
            assertNull(RustOfflineSessionNative.open(tmp,m,2,lib));assertNull(RustOfflineSessionNative.open(root,"../wrong",0,lib))
            val before=assertNotNull(RustOfflineSessionNative.open(root,m,2,lib));assertEquals(2,before.index);assertEquals(List(3){name},before.names)
            assertNull(RustOfflineSessionNative.open(root,m,2,lib));assertTrue(before.opened(6000));assertTrue(before.sample(3000,true));before.close();assertFalse(before.sample(5500,false))
            val saved=assertNotNull(RustOfflineSessionNative.open(root,null,0,lib));assertEquals(3000,saved.position);assertEquals(2,saved.index);assertTrue(saved.paused);saved.close()
            val emptyAfter="f".repeat(64)
            val cards=assertNotNull(RustOfflineSessionNative.saved(root,libraryPath=lib));assertEquals(1,cards.cards.size);assertFalse(cards.more)
            val id=cards.cards.single().id;assertEquals(saved.snapshot,id);assertEquals(3,cards.cards.single().count)
            assertTrue(assertNotNull(RustOfflineSessionNative.saved(root,emptyAfter,lib)).cards.isEmpty())
            val rows=assertNotNull(RustOfflineSessionNative.rows(root,id,lib));assertEquals(listOf(0,1,2),rows.map{it.occurrence});assertEquals(listOf(0,0,0),rows.map{it.sameAs});assertTrue(rows.all{it.ready})
            val cursor=root.resolve("player-session-v1");val initial=cursor.readBytes()
            media.resolve(m).delete();assertNotNull(RustOfflineSessionNative.open(root,"snapshot:$id",1,lib)).use{assertEquals(1,it.index);assertEquals(id,it.snapshot)}
            assertContentEquals(initial,cursor.readBytes());assertNull(RustOfflineSessionNative.open(root,"snapshot:$id",9,lib))
            assertNull(RustOfflineSessionNative.rows(root,"../media",lib))
            media.resolve(name).delete();assertTrue(assertNotNull(RustOfflineSessionNative.rows(root,id,lib)).none{it.ready});assertNull(RustOfflineSessionNative.open(root,"snapshot:$id",1,lib));assertNull(RustOfflineSessionNative.open(root,null,0,lib));assertTrue(root.resolve("player-session-v1").isFile)
        }finally{tmp.deleteRecursively()}
    }
}
