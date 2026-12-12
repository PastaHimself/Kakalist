package com.metrolist.android.perf

import android.content.Context
import android.os.Debug
import android.os.Looper
import java.io.Closeable
import java.io.File
import java.io.FileInputStream
import java.io.DataInputStream
import java.util.concurrent.ScheduledThreadPoolExecutor
import java.util.concurrent.TimeUnit

/** Only constructed by the pinned synthetic instrumentation fixture. No main-thread sleeps. */
internal class HomeSampler(private val ctx: Context, private val enabled: Boolean) : Closeable {
    private val timer = ScheduledThreadPoolExecutor(1)
    private var input: FileInputStream? = null
    private var started = false
    private var expired = false
    private var before = 0L
    private var armed = 0L
    private var stopped = 0L
    private val ns = 1_000_000L

    @Synchronized fun arm() {
        check(Looper.myLooper() !== Looper.getMainLooper() && !Debug.isDebuggerConnected())
        check(before == 0L)
        try {
            begin()
        } catch (failure: Throwable) {
            close()
            throw failure
        }
    }

    private fun begin() {
        val f = if (enabled) File.createTempFile("gate-", ".trace", ctx.cacheDir) else null
        try {
            timer.prestartCoreThread()
            before = System.nanoTime()
            if (f != null) {
                Debug.startMethodTracingSampling(f.absolutePath, ArtStacks.BUFFER, 5_000)
                started = true
                // The VM writes through an already open fd. Keep one private reader, unlink
                // immediately, then even process termination cannot leave a named trace.
                input = FileInputStream(f)
            }
        } finally {
            if (f != null) check(f.delete() && !f.exists())
        }
        armed = System.nanoTime()
        check(armed - before in 0..500 * ns)
        timer.schedule({ stop(true) }, 2_000 * ns - (armed - before), TimeUnit.NANOSECONDS)
        // Give the sampler a chance to see the pre-release stack. Same control pause.
        TimeUnit.MILLISECONDS.sleep(15)
    }

    @Synchronized private fun stop(timeout: Boolean) {
        if (stopped != 0L) return
        expired = timeout
        if (started) {
            started = false
            Debug.stopMethodTracing()
        }
        stopped = System.nanoTime()
    }

    fun finish(shelfNs: Long) {
        val left = shelfNs + 300 * ns - System.nanoTime()
        if (left > 0) TimeUnit.NANOSECONDS.sleep(left)
        stop(false)
        check(!expired && stopped - before in 1..2_500 * ns && stopped - shelfNs in 300 * ns..900 * ns)
    }

    // Only after the unchanged 2s frame follow-up has finished. No paths, names,
    // absolute times, trace bytes or stack strings appear in the receipt.
    fun counters(releasedNs: Long, shelfNs: Long, origin: Long, report: String): String {
        check(!expired && before > 0 && armed <= releasedNs && releasedNs < shelfNs && shelfNs < stopped)
        // Both v3 times are truncated to milliseconds. Use only the conservative
        // interior of the peak root measure nested entirely in this release window.
        val peak = Regex(""" root=[0-9]+:[0-9]+/([0-9]+)/[0-9]+@([0-9]+)""")
            .findAll(report).single().groupValues
        val wallMs = peak[1].toLong()
        val atMs = peak[2].toLong()
        check(wallMs in 2..2000 && atMs in 0..20000)
        val startNs = origin + (atMs + 1) * ns
        val endNs = origin + (atMs + wallMs) * ns
        check(startNs >= releasedNs && endNs <= shelfNs)
        if (!enabled) return "control"
        val stream = checkNotNull(input)
        val length = stream.channel.size()
        check(length in 32L..ArtStacks.FILE_LIMIT.toLong())
        val raw = ByteArray(length.toInt())
        try {
            DataInputStream(stream).readFully(raw)
            check(stream.read() == -1)
            return ArtStacks.decode(raw, before / 1000, armed / 1000, startNs / 1000, endNs / 1000, stopped / 1000)
        } finally {
            raw.fill(0)
        }
    }

    override fun close() {
        try {
            stop(false)
        } finally {
            timer.shutdownNow()
            input?.close()
        }
    }
}
