package com.metrolist.shared.cast

import com.metrolist.shared.model.SongItem
import com.metrolist.shared.settings.Settings
import com.metrolist.shared.youtube.playback.PlaybackResource
import com.russhwolf.settings.MapSettings
import java.net.*
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.CopyOnWriteArrayList
import javax.jmdns.JmDNS
import javax.jmdns.ServiceInfo
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.first
import kotlin.test.*
import org.junit.Assume.assumeTrue

/** Only runs inside the kernel-enforced private LAN created by smoke_fcast_lan.sh. */
class RustFcastLanTest {
    @Test fun realMdnsAndTcpClientDiscoverAndControlOnlyFixture()=runBlocking {
        assumeTrue(System.getenv("KAKALIST_PRIVATE_CAST_LAN")=="1")
        check(NetworkInterface.getNetworkInterfaces().toList().filter{it.isUp}.all{it.isLoopback||it.name=="fixture0"})
        val ip=InetAddress.getByName("192.168.77.1")
        check(NetworkInterface.getByName("fixture0").inetAddresses.toList().contains(ip))
        val library=requireNotNull(System.getenv("KAKALIST_TEST_PLAYLIST_JNI"));assertNotNull(RustFcast.policy(library))
        val server=ServerSocket(0,1,ip).apply{soTimeout=25000}
        val local=Settings(MapSettings()).apply{castEnabled=true}
        val scope=CoroutineScope(SupervisorJob()+Dispatchers.Default)
        val manager=JvmCastManager(scope,{JmDnsCastDiscovery{listOf(ip)}},{listOf(ip)},"fixture",local,
            streamPort=0,streamRequestTimeoutMs=60000,fcastLibraryPath=library)
        val announced=JmDNS.create(ip,"Fixture-Receiver");val seen=CopyOnWriteArrayList<Int>()
        val receiver=scope.async(Dispatchers.IO){server.accept().use{sock->
            sock.soTimeout=12000;val inp=sock.getInputStream();val out=sock.getOutputStream()
            fun response(op:Int,s:String){val b=s.encodeToByteArray();out.write(ByteBuffer.allocate(4).order(ByteOrder.LITTLE_ENDIAN).putInt(b.size+1).array());out.write(op);out.write(b);out.flush()}
            while(true){val head=inp.readNBytes(4);if(head.isEmpty())break;check(head.size==4)
                val n=ByteBuffer.wrap(head).order(ByteOrder.LITTLE_ENDIAN).int;check(n in 1..32000)
                val frame=inp.readNBytes(n);check(frame.size==n);val op=frame[0].toInt() and 255;seen+=op
                if(op==11)response(11,"{\"version\":3}")
                if(op==5)response(6,"{\"state\":1,\"time\":4,\"duration\":60}")
                if(op==8)response(7,"{\"volume\":0.3}")
                if(op==12)response(13,"")
            }
        }}
        try {
            manager.startDiscovery();announced.registerService(ServiceInfo.create("_fcast._tcp.local.","Kakalist-Fixture",server.localPort,""))
            val device=withTimeout(28000){manager.devices.first{ds->ds.any{it.port==server.localPort}}.first{it.port==server.localPort}}
            assertEquals(CastProtocol.FCAST,device.protocol);assertEquals(ip.hostAddress,device.host)
            val media=CastMedia(SongItem("fixture","Fixture",null,emptyList(),null),null,PlaybackResource("fixture","https://never-used.invalid/media",emptyMap(),null,null,mimeType="audio/mp4"),60000)
            assertFalse(manager.cast(device,media,0,true,1f),"Original provider and length checks must reject this fixture")
            // Valid-shaped synthetic metadata only: no real address/token; receiver never fetches the proxy URL.
            val safe=media.copy(resource=media.resource.copy(url="https://fixture.googlevideo.com/videoplayback",contentLengthBytes=4096))
            assertTrue(manager.cast(device,safe,0,true,1f),"cast rejection: ${manager.state.value.error}")
            manager.pause();manager.play();manager.seekTo(4000);manager.setVolume(0.3f)
            withTimeout(6000){manager.state.first{it.volume==0.3f && it.positionMs==4000L}}
            manager.stop();manager.disconnect(false);withTimeout(6000){receiver.await()}
            assertTrue(listOf(11,14,17,1,2,3,5,8,4).all{it in seen},"opcodes=$seen")
            println("PRIVATE_FCAST_LAN_OK: original JmDNS discovery, original client, handshake/play/pause/resume/seek/volume/stop/disconnect")
        } finally {manager.release();announced.close();server.close();receiver.cancel();scope.cancel()}
    }
}
