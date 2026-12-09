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
            media.resolve(name).delete();assertNull(RustOfflineSessionNative.open(root,null,0,lib));assertTrue(root.resolve("player-session-v1").isFile)
        }finally{tmp.deleteRecursively()}
    }
}
