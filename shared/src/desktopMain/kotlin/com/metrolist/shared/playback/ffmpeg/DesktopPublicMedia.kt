package com.metrolist.shared.playback.ffmpeg

import java.io.*
import java.util.concurrent.FutureTask
import java.util.concurrent.TimeUnit
import okhttp3.Interceptor
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Protocol
import okhttp3.Response
import okhttp3.ResponseBody.Companion.toResponseBody

/**
 * Applies only to previously resolved, explicitly public self-hosted media. No provider auth or URL
 * resolution.
 */
internal object DesktopPublicMedia {
    private const val CAP = 4 * 1024 * 1024
    private val allowedHeaders = setOf("accept", "accept-encoding", "range")
    private val range = Regex("bytes=([0-9]+)-([0-9]+)")

    fun configured(
        client: OkHttpClient,
        setting: String? = System.getenv("KAKALIST_RUST_PUBLIC_MEDIA_BIN"),
    ): OkHttpClient {
        val bin =
            setting?.let(::File)?.takeIf { it.isAbsolute && it.isFile && it.canExecute() }
                ?: return client
        return client
            .newBuilder()
            .addInterceptor(
                reader(bin) { u ->
                    (u.startsWith("https://upload.wikimedia.org/wikipedia/commons/") ||
                        u.startsWith("https://download.blender.org/peach/")) &&
                        u.none { it in "?#@%\\" || it.code < 33 || it.code > 126 } &&
                        ".." !in u
                }
            )
            .build()
    }

    /**
     * The internal eligibility injection is for isolated fixture tests; never exposed through app
     * settings.
     */
    internal fun reader(bin: File, eligible: (String) -> Boolean) = Interceptor { chain ->
        val req = chain.request()
        val url = req.url.toString()
        val m = range.matchEntire(req.header("Range") ?: "")
        val start = m?.groupValues?.get(1)?.toLongOrNull()
        val end = m?.groupValues?.get(2)?.toLongOrNull()
        if (
            req.method != "GET" ||
                !eligible(url) ||
                req.headers.names().any { it.lowercase() !in allowedHeaders } ||
                req.header("Accept-Encoding")?.lowercase() !in setOf(null, "identity") ||
                start == null ||
                end == null ||
                start > end ||
                end == Long.MAX_VALUE ||
                end - start >= CAP
        )
            return@Interceptor chain.proceed(req)
        val reply =
            try {
                read(bin, url, start, end) { chain.call().isCanceled() }
            } catch (e: Exception) {
                if (chain.call().isCanceled() || Thread.currentThread().isInterrupted)
                    throw InterruptedIOException("Public media request canceled")
                null
            } ?: return@Interceptor chain.proceed(req)
        val response =
            Response.Builder()
                .request(
                    req.newBuilder()
                        .tag(NativePublicRangeResponse::class.java, NativePublicRangeResponse)
                        .build()
                )
                .protocol(Protocol.HTTP_1_1)
                .code(reply.code)
                .message("Public audio")
        if (reply.code == 206)
            response.header("Content-Range", "bytes ${reply.first}-${reply.last}/${reply.total}")
        response
            .header("Content-Length", reply.bytes.size.toString())
            .body(reply.bytes.toResponseBody("application/octet-stream".toMediaType()))
            .build()
    }

    private data class Reply(
        val code: Int,
        val first: Long = 0,
        val last: Long = 0,
        val total: Long = 0,
        val bytes: ByteArray = byteArrayOf(),
    )

    private fun read(
        bin: File,
        url: String,
        start: Long,
        end: Long,
        canceled: () -> Boolean,
    ): Reply? {
        val builder =
            ProcessBuilder(bin.absolutePath, "bridge-media-range-v1")
                .redirectError(ProcessBuilder.Redirect.DISCARD)
        val env = builder.environment()
        val system =
            if (System.getProperty("os.name").startsWith("Windows", true)) env["SystemRoot"]
            else null
        env.clear()
        if (system != null) env["SystemRoot"] = system
        val p = builder.start()
        val read = FutureTask {
            DataInputStream(p.inputStream.buffered()).use { input ->
                require(input.readNBytes(8).contentEquals("KKRNG1\r\n".toByteArray()))
                when (val status = input.readUnsignedShort()) {
                    206 -> {
                        val first = input.readLong()
                        val last = input.readLong()
                        val total = input.readLong()
                        require(
                            total > 0 &&
                                first == start &&
                                last >= first &&
                                last == minOf(end, total - 1)
                        )
                        val count = (last - first + 1).toInt()
                        require(count in 1..CAP)
                        val bytes = input.readNBytes(count)
                        require(bytes.size == count && input.read() == -1)
                        Reply(206, first, last, total, bytes)
                    }
                    in 300..399,
                    in setOf(401, 403, 404, 410, 416, 429) -> {
                        require(input.read() == -1)
                        Reply(status)
                    }
                    else -> error("Invalid public media status")
                }
            }
        }
        try {
            Thread(read, "kakalist-public-range").apply {
                isDaemon = true
                start()
            }
            val utf = url.toByteArray(Charsets.UTF_8)
            if (utf.size > 2048) return null
            DataOutputStream(p.outputStream).use {
                it.write("KKARG1\r\n".toByteArray())
                it.writeLong(start)
                it.writeLong(end)
                it.writeInt(utf.size)
                it.write(utf)
            }
            val deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(9)
            while (!p.waitFor(40, TimeUnit.MILLISECONDS)) {
                if (canceled() || System.nanoTime() > deadline)
                    throw InterruptedIOException("Public media request stopped")
            }
            return if (p.exitValue() == 0) read.get(1, TimeUnit.SECONDS) else null
        } catch (interrupted: InterruptedException) {
            Thread.currentThread().interrupt()
            throw InterruptedIOException("Public media request interrupted")
        } finally {
            if (p.isAlive) p.destroyForcibly()
            read.cancel(true)
            p.inputStream.close()
        }
    }
}
