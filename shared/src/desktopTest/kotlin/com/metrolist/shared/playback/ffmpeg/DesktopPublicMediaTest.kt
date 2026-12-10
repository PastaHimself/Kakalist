package com.metrolist.shared.playback.ffmpeg

import com.metrolist.shared.settings.Settings
import com.russhwolf.settings.PropertiesSettings
import com.sun.net.httpserver.HttpServer
import java.io.*
import java.lang.reflect.Proxy
import java.net.InetSocketAddress
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.Properties
import java.util.concurrent.*
import java.util.concurrent.atomic.*
import javax.sound.sampled.SourceDataLine
import okhttp3.*
import okhttp3.ResponseBody.Companion.toResponseBody
import org.junit.After
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test

class DesktopPublicMediaTest {
    @Before
    fun setup() {
        Settings.replaceSharedForTest(Settings(PropertiesSettings(Properties())))
    }

    @After
    fun teardown() {
        Settings.replaceSharedForTest(null)
    }

    private fun fixture(): File {
        val path = System.getenv("KAKALIST_TEST_RANGE_FIXTURE")
        assumeTrue("test-only binary required", !path.isNullOrBlank())
        return File(requireNotNull(path)).also { require(it.isFile && it.canExecute()) }
    }

    private fun wav(): ByteArray {
        val data = ByteBuffer.allocate(44 + 8000 * 2).order(ByteOrder.LITTLE_ENDIAN)
        fun ascii(s: String) {
            data.put(s.toByteArray(Charsets.US_ASCII))
        }
        ascii("RIFF")
        data.putInt(data.capacity() - 8)
        ascii("WAVEfmt ")
        data.putInt(16)
        data.putShort(1)
        data.putShort(1)
        data.putInt(8000)
        data.putInt(16000)
        data.putShort(2)
        data.putShort(16)
        ascii("data")
        data.putInt(16000)
        repeat(8000) { data.putShort(((it % 43 - 21) * 430).toShort()) }
        return data.array()
    }

    private class Site(val bytes: ByteArray) : AutoCloseable {
        val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
        val pool = Executors.newCachedThreadPool()
        val requests = AtomicInteger()
        val mode = AtomicReference("ok")
        val entered = CountDownLatch(1)
        val url = "http://127.0.0.1:${server.address.port}/kakalist-test/generated.wav"

        init {
            server.executor = pool
            server.createContext("/kakalist-test/generated.wav") { x ->
                x.use {
                    requests.incrementAndGet()
                    require(
                        x.requestHeaders.getFirst("Cookie") == null &&
                            x.requestHeaders.getFirst("Authorization") == null
                    )
                    val m =
                        Regex("bytes=(\\d+)-(\\d+)")
                            .matchEntire(x.requestHeaders.getFirst("Range") ?: "")!!
                    val a = m.groupValues[1].toInt()
                    val b = minOf(m.groupValues[2].toInt(), bytes.lastIndex)
                    when (mode.get()) {
                        "403" -> {
                            x.sendResponseHeaders(403, -1)
                            return@use
                        }
                        "redirect" -> {
                            x.responseHeaders.set("Location", "/must-not-follow")
                            x.sendResponseHeaders(302, -1)
                            return@use
                        }
                        "stall" -> {
                            entered.countDown()
                            Thread.sleep(3100)
                        }
                    }
                    if (a > b) {
                        x.sendResponseHeaders(416, -1)
                        return@use
                    }
                    val last = if (mode.get() == "bad-range") b - 1 else b
                    x.responseHeaders.set("Content-Range", "bytes $a-$last/${bytes.size}")
                    x.sendResponseHeaders(206, (b - a + 1).toLong())
                    val _ = runCatching { x.responseBody.write(bytes, a, b - a + 1) }
                }
            }
            server.start()
        }

        override fun close() {
            server.stop(0)
            pool.shutdownNow()
        }
    }

    private fun client(site: Site, bin: File, fallback: AtomicInteger): OkHttpClient =
        OkHttpClient.Builder()
            .addInterceptor(DesktopPublicMedia.reader(bin) { it == site.url })
            .addInterceptor {
                fallback.incrementAndGet()
                Response.Builder()
                    .request(it.request())
                    .protocol(Protocol.HTTP_1_1)
                    .code(502)
                    .message("controlled fallback")
                    .body(byteArrayOf().toResponseBody())
                    .build()
            }
            .build()

    private fun range(
        c: OkHttpClient,
        url: String,
        r: String = "bytes=0-127",
        secret: Boolean = false,
    ): Call =
        c.newCall(
            Request.Builder()
                .url(url)
                .header("Range", r)
                .also { if (secret) it.header("Authorization", "synthetic-test-only") }
                .build()
        )

    @Test(timeout = 35000)
    fun controlledSourceFeedsRealPlayerAndProducesPcm() {
        val bin = fixture()
        val data = wav()
        Site(data).use { site ->
            val fallback = AtomicInteger()
            val c = client(site, bin, fallback)
            fun source() =
                HttpRangeInputStream(
                    httpClient = c,
                    url = site.url,
                    requestHeaders = emptyMap(),
                    mediaSize = data.size.toLong(),
                    chunkSize = 4096,
                )
            source().use {
                it.seekToMediaPosition(9000)
                assertArrayEquals(data.copyOfRange(9000, 9473), it.readNBytes(473))
                it.seekToMediaPosition(data.size.toLong())
                assertEquals(-1, it.read())
            }
            val pcm = ByteArrayOutputStream()
            val decoder = AudioDecoder(source(), data.size)
            try {
                assertEquals(8000, decoder.sampleRate)
                assertEquals(1, decoder.audioChannels)
                while (true) {
                    pcm.write(decoder.readPCMFrame() ?: break)
                }
            } finally {
                decoder.close()
            }
            assertArrayEquals(data.copyOfRange(44, data.size), pcm.toByteArray())
            val out = ByteArrayOutputStream()
            val finished = CountDownLatch(1)
            val error = AtomicReference<Throwable?>()
            val frames = AtomicLong()
            val line =
                Proxy.newProxyInstance(
                    javaClass.classLoader,
                    arrayOf(SourceDataLine::class.java),
                ) { _, m, args ->
                    when (m.name) {
                        "write" -> {
                            val n = args[2] as Int
                            out.write(args[0] as ByteArray, args[1] as Int, n)
                            frames.addAndGet((n / 2).toLong())
                            n
                        }
                        "isOpen",
                        "isRunning",
                        "isActive" -> true
                        "available",
                        "getBufferSize" -> 65536
                        "getLongFramePosition" -> frames.get()
                        "getFramePosition" -> frames.get().toInt()
                        "getMicrosecondPosition" -> frames.get() * 125
                        else ->
                            when (m.returnType) {
                                Boolean::class.javaPrimitiveType -> false
                                Int::class.javaPrimitiveType -> 0
                                Long::class.javaPrimitiveType -> 0L
                                else -> null
                            }
                    }
                } as SourceDataLine
            val player =
                AudioPlayer(
                    onPlaybackCompleted = { finished.countDown() },
                    onPlaybackFailed = { _, t ->
                        error.set(t)
                        finished.countDown()
                    },
                    rendererFactory = { rate, channels, _ -> AudioRenderer(rate, channels, line) },
                )
            try {
                assertTrue(
                    "production AudioPlayer must prepare",
                    player.prepareStream(source(), data.size, true),
                )
                player.play()
                assertTrue("playback completion", finished.await(12, TimeUnit.SECONDS))
                assertNull(error.get())
                assertTrue(out.size() > 4000)
                assertTrue(out.toByteArray().any { it.toInt() != 0 })
            } finally {
                player.close()
            }
            assertEquals(0, fallback.get())
            assertTrue(site.requests.get() >= 3)
            println(
                "Generated 8kHz mono PCM matched all 16000 bytes; production AudioPlayer completed via a recording JavaSound sink, no host speaker or alternate HTTP."
            )
        }
    }

    @Test(timeout = 25000)
    fun refusalInvalidRangeAndCancellationStayBounded() {
        val bin = fixture()
        Site(wav()).use { site ->
            val fallback = AtomicInteger()
            val c = client(site, bin, fallback)
            range(c, site.url, "bytes=16000-17000").execute().use {
                assertEquals(206, it.code)
                assertEquals(44, it.body.bytes().size)
            }
            range(c, site.url, "bytes=17000-18000").execute().use { assertEquals(416, it.code) }
            site.mode.set("403")
            range(c, site.url).execute().use { assertEquals(403, it.code) }
            assertEquals(0, fallback.get())
            val beforeDenial = site.requests.get()
            val renew = AtomicInteger()
            HttpRangeInputStream(
                    httpClient = c,
                    url = site.url,
                    requestHeaders = emptyMap(),
                    mediaSize = 16044,
                    renewUrl = {
                        renew.incrementAndGet()
                        null
                    },
                )
                .use { assertTrue(runCatching { it.read() }.isFailure) }
            assertEquals(beforeDenial + 1, site.requests.get())
            assertEquals(0, renew.get())
            site.mode.set("redirect")
            range(c, site.url).execute().use {
                assertEquals(302, it.code)
                assertNull(it.header("Location"))
            }
            assertEquals(0, fallback.get())
            for (mode in listOf("bad-range", "stall")) {
                site.mode.set(mode)
                range(c, site.url).execute().use { assertEquals(502, it.code) }
            }
            assertEquals(2, fallback.get())
            val before = site.requests.get()
            range(c, site.url, secret = true).execute().use { assertEquals(502, it.code) }
            assertEquals(before, site.requests.get())
            site.mode.set("stall")
            val call = range(c, site.url)
            val pool = Executors.newSingleThreadExecutor()
            try {
                val work = pool.submit<Boolean> { runCatching { call.execute().close() }.isFailure }
                val end = System.nanoTime() + TimeUnit.SECONDS.toNanos(3)
                while (site.requests.get() == before && System.nanoTime() < end) Thread.sleep(15)
                assertTrue(site.requests.get() > before)
                call.cancel()
                assertTrue(work.get(1, TimeUnit.SECONDS))
                assertEquals(3, fallback.get())
            } finally {
                pool.shutdownNow()
            }
        }
    }

    @Test(timeout = 45000)
    fun generatedVorbisWithIndependentFileAndBothRangeControls() {
        val bin = fixture()
        val dir = java.nio.file.Files.createTempDirectory("kakalist-vorbis-test").toFile()
        try {
            val file = File(dir, "generated.ogg")
            val generate =
                ProcessBuilder(
                        "ffmpeg",
                        "-nostdin",
                        "-v",
                        "error",
                        "-f",
                        "lavfi",
                        "-i",
                        "sine=frequency=440:sample_rate=44100:duration=10",
                        "-c:a",
                        "libvorbis",
                        file.absolutePath,
                    )
                    .start()
            check(generate.waitFor(10, TimeUnit.SECONDS) && generate.exitValue() == 0) {
                "ffmpeg Vorbis fixture generator failed"
            }
            val reference =
                ProcessBuilder(
                        "ffmpeg",
                        "-nostdin",
                        "-v",
                        "error",
                        "-i",
                        file.absolutePath,
                        "-ac",
                        "1",
                        "-ar",
                        "44100",
                        "-f",
                        "s16le",
                        "pipe:1",
                    )
                    .start()
            val expected = reference.inputStream.readBytes()
            check(reference.waitFor(5, TimeUnit.SECONDS) && reference.exitValue() == 0)
            assertEquals(441000, expected.size / 2)
            fun collect(d: AudioDecoder): ByteArray {
                val out = ByteArrayOutputStream()
                try {
                    while (true) {
                        out.write(d.readPCMFrame() ?: break)
                    }
                } finally {
                    d.close()
                }
                return out.toByteArray()
            }
            val bytes = file.readBytes()
            Site(bytes).use { site ->
                val fallback = AtomicInteger()
                fun source(c: OkHttpClient) =
                    HttpRangeInputStream(
                        httpClient = c,
                        url = site.url,
                        requestHeaders = emptyMap(),
                        mediaSize = bytes.size.toLong(),
                        chunkSize = 4096,
                    )
                val native = client(site, bin, fallback)
                assertArrayEquals(bytes, source(native).use { it.readBytes() })
                val disk = collect(AudioDecoder(file.absolutePath))
                val memory = collect(AudioDecoder(java.io.ByteArrayInputStream(bytes), bytes.size))
                val kotlin = collect(AudioDecoder(source(OkHttpClient()), bytes.size))
                val rust = collect(AudioDecoder(source(native), bytes.size))
                println(
                    "Generated Vorbis PCM sample counts: system=" +
                        expected.size / 2 +
                        ", application file=" +
                        disk.size / 2 +
                        ", memory=" +
                        memory.size / 2 +
                        ", Kotlin range=" +
                        kotlin.size / 2 +
                        ", Rust range=" +
                        rust.size / 2
                )
                assertArrayEquals(kotlin, rust)
                assertArrayEquals(disk, rust)
                assertArrayEquals(memory, rust)
                assertEquals("the complete ten seconds must decode", 441000, rust.size / 2)
                assertEquals(0, fallback.get())
            }
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test(timeout = 50000)
    fun optionalLicensedPublicToneThroughProductionTransport() {
        assumeTrue(
            "separate licensed network smoke",
            System.getenv("KAKALIST_TEST_PUBLIC_MEDIA_LIVE") == "1",
        )
        val binary = requireNotNull(System.getenv("KAKALIST_TEST_RUST_BIN"))
        // Public-domain sine tone by Pracchia-78, released at
        // commons.wikimedia.org/wiki/File:440_Hz.ogg.
        val url = "https://upload.wikimedia.org/wikipedia/commons/b/bc/440_Hz.ogg"
        val native = DesktopPublicMedia.configured(OkHttpClient(), binary)
        val other = AtomicInteger()
        val client =
            native
                .newBuilder()
                .addInterceptor {
                    other.incrementAndGet()
                    throw IOException("Non-native transport is forbidden in this proof")
                }
                .build()
        fun source() =
            HttpRangeInputStream(
                httpClient = client,
                url = url,
                requestHeaders = emptyMap(),
                mediaSize = 38073L,
                chunkSize = 16384,
            )
        val complete = source().use { it.readBytes() }
        assertEquals(38073, complete.size)
        assertEquals(
            "287abdcdec5b1c83846b72a6dda99e5f8ee996b3f89e4c04a27ce95971638287",
            java.util.HexFormat.of()
                .formatHex(java.security.MessageDigest.getInstance("SHA-256").digest(complete)),
        )
        val baseline = AudioDecoder(java.io.ByteArrayInputStream(complete), 38073)
        var baselineBytes = 0L
        try {
            while (true) {
                baselineBytes += (baseline.readPCMFrame() ?: break).size
            }
        } finally {
            baseline.close()
        }
        val decoder = AudioDecoder(source(), 38073)
        try {
            var samples = 0
            var changes = 0
            var previous = 0
            while (true) {
                val bytes = decoder.readPCMFrame() ?: break
                val pcm = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN).asShortBuffer()
                while (pcm.remaining() >= decoder.audioChannels) {
                    val x = pcm.get().toInt()
                    repeat(decoder.audioChannels - 1) { pcm.get() }
                    if (previous < 0 && x >= 0) changes++
                    previous = x
                    samples++
                }
            }
            val duration = samples.toDouble() / decoder.sampleRate
            println(
                "Native range compressed bytes match sha256; audio channels=" +
                    decoder.audioChannels +
                    ", sampleRate=" +
                    decoder.sampleRate +
                    ", preloaded decoder bytes=" +
                    baselineBytes +
                    ", streamed samples=" +
                    samples
            )
            assertTrue("duration: " + duration, duration in 9.8..10.2)
            val frequency = changes / duration
            assertTrue("frequency: " + frequency, frequency in 435.0..445.0)
            assertEquals(0, other.get())
            println(
                "Public-domain tone decoded over production Rust TLS from Wikimedia: duration=" +
                    duration +
                    "s, frequency=" +
                    frequency +
                    "Hz, zero fallback calls."
            )
        } finally {
            decoder.close()
        }
    }
}
