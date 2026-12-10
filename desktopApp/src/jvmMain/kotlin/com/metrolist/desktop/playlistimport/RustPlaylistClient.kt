package com.metrolist.desktop.playlistimport

import java.io.BufferedInputStream
import java.io.DataInputStream
import java.io.File
import java.io.IOException
import java.nio.ByteBuffer
import java.nio.charset.StandardCharsets
import java.util.concurrent.ExecutionException
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException

/** ABI v1 of rust/player; platform policy stays with the importing app. */
internal object RustPlaylistClient {
    private val magic = byteArrayOf(75, 75, 77, 51, 85, 1, 13, 10)
    private const val MAX_TRACKS = 100_000
    private const val MAX_BYTES = 200L * 1024 * 1024 + 4
    data class Record(val reference: String, val label: Pair<String, String>?)

    // Explicit absolute executable only. Never search PATH, cwd, or the imported playlist directory.
    fun configured(file: File, setting: String? = System.getenv("KAKALIST_RUST_PLAYLIST_BIN")): File? {
        if (file.extension.lowercase() !in setOf("m3u", "m3u8") || setting.isNullOrBlank()) return null
        val binary = File(setting)
        require(binary.isAbsolute && binary.isFile && binary.canExecute()) { "Rust playlist engine must be an absolute executable file" }
        return binary
    }

    internal fun decode(input: DataInputStream): List<Record> {
        val header = ByteArray(magic.size).also(input::readFully)
        if (!header.contentEquals(magic)) throw IOException("Unsupported Rust playlist protocol")
        val count = input.readInt()
        if (count !in 0..MAX_TRACKS) throw IOException("Invalid Rust playlist track count")
        var left = MAX_BYTES
        fun string(): String {
            val size = input.readInt()
            if (size < 0 || size > left) throw IOException("Invalid Rust playlist field length")
            left -= size
            val bytes = input.readNBytes(size)
            if (bytes.size != size) throw IOException("Truncated Rust playlist field")
            return StandardCharsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(bytes)).toString()
        }
        val result = ArrayList<Record>(count)
        repeat(count) {
            val reference = string()
            if (reference.isBlank() || '\u0000' in reference) throw IOException("Invalid Rust playlist reference")
            val label = when (input.readUnsignedByte()) {
                0 -> null
                1 -> string() to string()
                else -> throw IOException("Invalid Rust playlist label marker")
            }
            result.add(Record(reference, label))
        }
        if (input.read() != -1) throw IOException("Unexpected trailing Rust playlist data")
        return result
    }

    fun read(executable: File, file: File, timeoutSeconds: Long = 30): List<Record> {
        val process = ProcessBuilder(executable.absolutePath, "bridge-m3u-v1", file.absolutePath)
            .redirectError(ProcessBuilder.Redirect.DISCARD).start()
        process.outputStream.close()
        val reader = Executors.newSingleThreadExecutor { runnable -> Thread(runnable, "kakalist-rust-playlist").apply { isDaemon = true } }
        val records = reader.submit<List<Record>> {
            DataInputStream(BufferedInputStream(process.inputStream)).use(::decode)
        }
        val deadline = System.nanoTime() + TimeUnit.SECONDS.toNanos(timeoutSeconds)
        try {
            val decoded = records.get(timeoutSeconds, TimeUnit.SECONDS)
            if (!process.waitFor((deadline - System.nanoTime()).coerceAtLeast(0), TimeUnit.NANOSECONDS)) throw TimeoutException()
            if (process.exitValue() != 0) throw IOException("Rust playlist engine exited with code ${process.exitValue()}")
            return decoded
        } catch (error: ExecutionException) {
            throw IOException("Rust playlist engine returned invalid or incomplete data", error.cause)
        } catch (error: TimeoutException) {
            throw IOException("Rust playlist engine timed out", error)
        } finally {
            if (process.isAlive) process.destroyForcibly()
            records.cancel(true)
            reader.shutdownNow()
        }
    }
}
