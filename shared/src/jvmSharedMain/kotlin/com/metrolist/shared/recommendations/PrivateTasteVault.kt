package com.metrolist.shared.recommendations

import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.io.DataOutputStream
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.IOException
import java.util.UUID
import java.util.zip.CRC32

/** Worker-only persistence. The process owner supplies a dedicated app-private no-backup directory.
 * No disk lookup in the constructor, on a disabled read/write, or while publishing a cached rail.
 * Only one vault may own a root; the process factory preserves one authority across owner recreation. A permit is
 * an identity object (not a serializable flag). The namespace UUID is random and consent-scoped;
 * it must not be a raw account identifier or reused after deletion. */
internal class PrivateTasteVault private constructor(private val directory: () -> File) {
    class Permit internal constructor(internal val scope: UUID)
    private val lock = Any()
    private val disk = Any()
    private var current: Permit? = null
    private var erasePending = false
    // Do not reopen prior-process bytes merely because a UUID was presented. No trusted durable
    // consent owner is wired into the app; pending/crashed grants fail closed on next open.
    // This deliberately disables cross-restart learning until separate durable consent is built.
    private var wroteThisLifetime = false


    /** Must be called only after independent, explicit local consent. Account changes must revoke. */
    fun grant(scope: UUID): Permit? = synchronized(lock) {
        if (erasePending || current != null) null else Permit(scope).also { current = it }
    }

    /** Invalidate queued writes/results immediately, before the owner enqueues the disk erase. */
    /** Roll back a newly minted permit if no I/O task could be submitted. */
    fun abandonUnstarted(p: Permit) = synchronized(lock) {
        if (current === p) current = null
    }

    fun revoke(p: Permit): Boolean = synchronized(lock) {
        if (current !== p) return false
        wroteThisLifetime = false
        current = null
        erasePending = true
        true
    }

    fun allowed(p: Permit): Boolean = synchronized(lock) { current === p && !erasePending }

    /** Keep this callback short and nonblocking: only publish immutable results, never do I/O. */
    fun publishIfCurrent(p: Permit, publish: () -> Unit): Boolean = synchronized(lock) {
        if (current !== p || erasePending) false else { publish(); true }
    }

    /** The caller must handle false (do not report successful deletion). No regrant before success. */
    fun eraseOnWorker(): Boolean = synchronized(disk) {
        if (!synchronized(lock) { erasePending }) return false
        try {
            val root = directory()
            val erased = listOf("active.v1", "active.tmp").all { name ->
                val f = File(root, name)
                !f.exists() || f.delete()
            }
            if (erased) synchronized(lock) { erasePending = false }
            erased
        } catch (_: IOException) { false } catch (_: SecurityException) { false }
    }

    sealed interface Read {
        data object Denied : Read
        data object Missing : Read
        data object Invalid : Read
        data class Found(val observations: List<LocalObservation>) : Read
    }

    fun readOnWorker(p: Permit): Read = synchronized(disk) {
        if (!allowed(p)) return Read.Denied
        val read = try {
            val root = directory()
            val file = File(root, "active.v1")
            val temp = File(root, "active.tmp")
            if (!synchronized(lock) { wroteThisLifetime }) {
                // Crash-left bytes are discarded without even decoding them. Surface any failed cleanup.
                if (listOf(file,temp).all { !it.exists() || it.delete() }) Read.Missing else Read.Invalid
            } else if (!file.exists()) Read.Missing else {
                val buf = ByteArray(MAX_BYTES + 1)
                val size = FileInputStream(file).use { input ->
                    var n = 0
                    while (n < buf.size) {
                        val add = input.read(buf, n, buf.size - n)
                        if (add < 0) break
                        n += add
                    }
                    n
                }
                decode(p.scope, buf, size)?.let(Read::Found) ?: Read.Invalid
            }
        } catch (_: IOException) { Read.Invalid } catch (_: SecurityException) { Read.Invalid }
        if (allowed(p)) read else Read.Denied
    }

    /** Data write/fsync outside the state lock; same-directory rename is the sole commit point.
     * Android/Linux atomic rename replaces the prior whole file or fails (no delete fallback). */
    fun writeOnWorker(p: Permit, rows: List<LocalObservation>): Boolean = synchronized(disk) {
        if (!allowed(p) || rows.size > 96 || rows.any { !it.valid() }) return false
        try {
            val bytes = encode(p.scope, rows)
            val root = directory()
            if (!root.isDirectory && !root.mkdirs() && !root.isDirectory) return false
            val target = File(root, "active.v1")
            val temp = File(root, "active.tmp")
            try {
                FileOutputStream(temp).use { out -> out.write(bytes); out.fd.sync() }
                synchronized(lock) {
                    if (current !== p || erasePending || !temp.renameTo(target)) false else {
                        wroteThisLifetime = true
                        true
                    }
                }
            } finally { if (temp.exists()) temp.delete() }
        } catch (_: IOException) { false } catch (_: SecurityException) { false }
    }

    companion object {
        private var processVault: PrivateTasteVault? = null
        /** For the main application process only. Factory creation does not evaluate the directory. */
        @Synchronized fun forProcess(directory: () -> File): PrivateTasteVault =
            processVault ?: PrivateTasteVault(directory).also { processVault = it }
        /** Tests simulate distinct process lifetimes without sharing the production singleton. */
        internal fun isolatedForTest(directory: () -> File) = PrivateTasteVault(directory)

        private const val MAGIC = 0x4b525031 // KRP1
        private const val MAX_BYTES = 32768
        private fun encode(scope: UUID, rows: List<LocalObservation>): ByteArray {
            val buffer = ByteArrayOutputStream()
            val data = DataOutputStream(buffer)
            data.writeInt(MAGIC)
            data.writeLong(scope.mostSignificantBits)
            data.writeLong(scope.leastSignificantBits)
            data.writeByte(rows.size)
            for (row in rows) {
                data.writeUTF(row.key.track)
                data.writeUTF(row.key.artist.orEmpty())
                data.writeLong(row.key.tags)
                data.writeByte(row.signal)
                data.writeLong(row.seconds)
            }
            val crc = CRC32().apply { update(buffer.toByteArray()) }.value
            data.writeInt(crc.toInt())
            return buffer.toByteArray()
        }
        private fun decode(scope: UUID, bytes: ByteArray, n: Int): List<LocalObservation>? {
            if (n !in 25..MAX_BYTES) return null
            val expected = DataInputStream(ByteArrayInputStream(bytes, n - 4, 4)).readInt()
            if (CRC32().apply { update(bytes, 0, n - 4) }.value.toInt() != expected) return null
            val data = DataInputStream(ByteArrayInputStream(bytes, 0, n - 4))
            if (data.readInt() != MAGIC || data.readLong() != scope.mostSignificantBits ||
                data.readLong() != scope.leastSignificantBits) return null
            val count = data.readUnsignedByte()
            if (count > 96) return null
            val rows = ArrayList<LocalObservation>(count)
            repeat(count) {
                val key = NativeKey(data.readUTF(), data.readUTF().ifEmpty { null }, data.readLong())
                val row = LocalObservation(key, data.readUnsignedByte(), data.readLong())
                if (!row.valid()) return null
                rows.add(row)
            }
            return if (data.available() == 0) rows.toList() else null
        }
    }
}
