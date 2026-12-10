package com.metrolist.desktop.search

import com.metrolist.shared.model.SearchCandidate
import com.metrolist.shared.model.SearchPagePlanner
import com.metrolist.shared.model.SearchSelection
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runInterruptible
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.File
import java.io.IOException
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

internal object DesktopRustSearch {
    private const val CAP = 8 * 1024 * 1024
    private val requestMagic = "KKSRQ1\r\n".toByteArray(Charsets.US_ASCII)
    private val replyMagic = "KKSRR1\r\n".toByteArray(Charsets.US_ASCII)

    fun configured(setting: String? = System.getenv("KAKALIST_RUST_SEARCH_BIN")): SearchPagePlanner? {
        if (setting.isNullOrBlank()) return null
        val executable = File(setting)
        if (!executable.isAbsolute || !executable.isFile || !executable.canExecute()) return null
        return SearchPagePlanner { rows, episodes, hasNext, used ->
            runInterruptible(Dispatchers.IO) { invoke(executable, rows, episodes, hasNext, used) }
        }
    }

    private fun invoke(bin: File, rows: List<SearchCandidate>, episodes: Boolean, hasNext: Boolean, used: Boolean): SearchSelection {
        require(rows.size <= 100_000)
        val payload = ByteArrayOutputStream()
        DataOutputStream(payload).use { data ->
            data.write(requestMagic)
            data.writeByte((if (episodes) 1 else 0) or (if (hasNext) 2 else 0) or (if (used) 4 else 0))
            data.writeInt(rows.size)
            rows.forEach { row ->
                val bytes = row.id.toByteArray(Charsets.UTF_8)
                require(bytes.size <= 4096 && payload.size().toLong() + 5 + bytes.size <= CAP)
                data.writeInt(bytes.size)
                data.write(bytes)
                data.writeBoolean(row.episode)
            }
        }
        val child = ProcessBuilder(bin.absolutePath, "bridge-search-v1").redirectError(ProcessBuilder.Redirect.DISCARD).start()
        val io = Executors.newFixedThreadPool(2) { r -> Thread(r, "kakalist-search-bridge").apply { isDaemon = true } }
        try {
            val writer = io.submit { child.outputStream.use { payload.writeTo(it) } }
            val reader = io.submit<ByteArray> {
                child.inputStream.use { it.readNBytes(8 + 1 + 4 + rows.size * 4 + 1) }
            }
            if (!child.waitFor(4, TimeUnit.SECONDS)) throw IOException("Native search planner timed out")
            if (child.exitValue() != 0) throw IOException("Native search planner exited unsuccessfully")
            writer.get(1, TimeUnit.SECONDS)
            val output = reader.get(1, TimeUnit.SECONDS)
            return DataInputStream(ByteArrayInputStream(output)).use { stream ->
                require(stream.readNBytes(replyMagic.size).contentEquals(replyMagic))
                val keep = stream.readUnsignedByte()
                require(keep == 0 || keep == 1)
                val count = stream.readInt()
                require(count in 0..rows.size && output.size == 13 + 4 * count)
                SearchSelection(List(count) { stream.readInt() }, keep == 1)
            }
        } finally {
            if (child.isAlive) child.destroyForcibly()
            io.shutdownNow()
        }
    }
}
