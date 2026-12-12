package com.metrolist.android.perf

import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * Android 15 ART runtime/trace.cc: CompareAndUpdateStackTrace logs the difference
 * between consecutive stacks. An unchanged stack produces NO RECORDS. Only count
 * changed-stack observations, never present these counts as samples or CPU time.
 */
internal object ArtStacks {
    const val BUFFER = 4 * 1024 * 1024
    const val FILE_LIMIT = BUFFER + 2 * 1024 * 1024
    private enum class Bucket { chip, song, header, speed, masthead, coverRail, carousel, grid, listShelf, shelfBuild, publish, wrapped,
        text, lazy, subcompose, material, layout, compose, draw, other }
    private data class Tag(val bucket: Bucket, val entry: Boolean = false)

    private fun classify(owner: String, method: String): Tag {
        val name = owner.replace('/', '.')
        val pkg = "com.metrolist.shared.ui."
        fun screen(symbol: String) = name.startsWith(pkg + "screens.HomeContentKt") &&
            (method.contains(symbol) || name.contains(symbol))
        val bucket = when {
            name.startsWith(pkg + "components.ChipShelfKt") -> Bucket.chip
            name.startsWith(pkg + "components.YTItemCardsKt") -> Bucket.song
            screen("HomeListItem") -> Bucket.song
            screen("HomeShelfHeader") -> Bucket.header
            screen("HomeCarouselShelf") || screen("CarouselItem") -> Bucket.carousel
            screen("HomeGridShelf") || screen("GridShelfItem") -> Bucket.grid
            screen("HomeListShelf") -> Bucket.listShelf
            name.startsWith(pkg + "screens.KakalistHomeEditionKt") && (method.contains("CoverRail") || name.contains("CoverRail")) -> Bucket.coverRail
            name.startsWith(pkg + "components.SpeedDialGridKt") -> Bucket.speed
            name.startsWith(pkg + "screens.KakalistHomeEditionKt") && (method.contains("Masthead") || name.contains("Masthead")) -> Bucket.masthead
            name.startsWith(pkg + "screens.HomeShelfBuilder") || name.startsWith(pkg + "screens.HomeShelfCache") -> Bucket.shelfBuild
            name.startsWith("com.metrolist.shared.viewmodels.HomeViewModel") -> Bucket.publish
            name.startsWith(pkg + "wrapped.WrappedHomeCardKt") -> Bucket.wrapped
            name.startsWith("android.text.") || name.startsWith("android.graphics.fonts.") ||
                name.startsWith("androidx.compose.ui.text.") || name.startsWith("androidx.compose.foundation.text.") -> Bucket.text
            name.startsWith("androidx.compose.foundation.lazy.") -> Bucket.lazy
            name.startsWith("androidx.compose.ui.layout.") && name.contains("Subcompose") -> Bucket.subcompose
            name.startsWith("androidx.compose.material3.") -> Bucket.material
            name.startsWith("androidx.compose.ui.node.") || name.startsWith("androidx.compose.ui.layout.") -> Bucket.layout
            name.startsWith("androidx.compose.runtime.") -> Bucket.compose
            name.startsWith("androidx.compose.ui.graphics.") || name.startsWith("android.graphics.") -> Bucket.draw
            else -> Bucket.other
        }
        return Tag(bucket, name == "android.app.ActivityThread" && method == "main")
    }

    /** All absolute clocks stay in memory, in monotonic microseconds. */
    fun decode(raw: ByteArray, armBefore: Long, armAfter: Long, windowStart: Long, windowEnd: Long, stop: Long): String {
        check(raw.size in 32..FILE_LIMIT)
        check(armBefore <= armAfter && armAfter <= windowStart && windowStart < windowEnd && windowEnd < stop)
        check(stop - armBefore in 1..2_500_000)
        var at = 0
        fun line(): String {
            val a = at
            while (at < raw.size && raw[at] != 10.toByte()) {
                check(at < 2 * 1024 * 1024 && at - a < 8_192)
                at++
            }
            check(at < raw.size)
            return String(raw, a, at - a, Charsets.UTF_8).also { at++ }
        }
        check(line() == "*version")
        val version = line().toIntOrNull()
        check(version == 2 || version == 3)
        val info = mutableMapOf<String, String>()
        while (true) {
            val s = line()
            if (s == "*threads") break
            check(info.size < 32 && '=' in s && info.put(s.substringBefore('='), s.substringAfter('=')) == null)
        }
        check(info["vm"] == "art" && info["data-file-overflow"] == "false")
        val dual = version == 3
        check(info["clock"] == if (dual) "dual" else "wall")
        val elapsed = checkNotNull(info["elapsed-time-usec"]?.toLongOrNull())
        check(elapsed in 1..2_500_000)
        var main = -1
        val tids = mutableSetOf<Int>()
        while (true) {
            val s = line()
            if (s == "*methods") break
            val tid = checkNotNull(s.substringBefore('\t').toIntOrNull())
            check(tid in 0..65535 && tids.size < 2048 && tids.add(tid))
            if (s.substringAfter('\t') == "main") { check(main < 0); main = tid }
        }
        check(main >= 0)
        val tags = HashMap<Int, Tag>()
        while (true) {
            val s = line()
            if (s == "*end") break
            val f = s.split('\t', limit = 5)
            check(f.size == 5 && tags.size < 32768)
            val id = checkNotNull(f[0].removePrefix("0x").toIntOrNull(16))
            check(id >= 0 && id and 3 == 0 && tags.put(id, classify(f[1], f[2])) == null)
        }
        val buf = ByteBuffer.wrap(raw).order(ByteOrder.LITTLE_ENDIAN)
        val rec = if (dual) 14 else 10
        check(raw.size - at in 32..BUFFER && buf.getInt(at) == 0x574f4c53)
        check(buf.getShort(at + 4).toInt() == version && buf.getShort(at + 6).toInt() == 32)
        if (dual) check(buf.getShort(at + 16).toInt() == rec)
        val origin = buf.getLong(at + 8)
        check(origin in armBefore - 1000..armAfter + 1000 && origin <= windowStart)
        check(origin + elapsed >= windowEnd && origin + elapsed <= stop + 5000)
        at += 32
        check((raw.size - at) % rec == 0 && info["num-method-calls"]?.toIntOrNull() == (raw.size - at) / rec)

        val path = IntArray(1024)
        var depth = 0
        var last = -1L
        var cpu = -1
        var cursor = windowStart
        var maxGap = 0L
        var n = 0
        var framework = 0
        var specific = 0
        val owners = IntArray(Bucket.entries.size)
        val engine = IntArray(owners.size)
        fun observe() {
            if (last !in windowStart until windowEnd) return
            check(depth > 0)
            var foundMain = false
            var owner = Bucket.other
            var work = Bucket.other
            for (i in 0 until depth) {
                val t = checkNotNull(tags[path[i]])
                if (t.entry) foundMain = true
                when (t.bucket) {
                    Bucket.other -> Unit
                    in Bucket.chip..Bucket.wrapped -> owner = t.bucket
                    else -> work = t.bucket
                }
            }
            check(foundMain)
            n++
            owners[owner.ordinal]++
            engine[work.ordinal]++
            if (owner != Bucket.other) specific++
            if (work != Bucket.other) framework++
            maxGap = maxOf(maxGap, last - cursor)
            cursor = last
        }

        while (at < raw.size) {
            val p = at
            at += rec
            if (buf.getShort(p).toInt() and 65535 != main) continue
            val value = buf.getInt(p + 2)
            val id = value and -4
            check(tags.containsKey(id))
            val delta = buf.getInt(p + rec - 4)
            check(delta >= 0 && delta <= elapsed + 1000)
            val time = origin + delta
            check(time >= last)
            if (dual) {
                val tick = buf.getInt(p + 6)
                check(tick >= 0 && tick >= cpu && (time != last || tick == cpu))
                cpu = tick
            }
            if (time != last) { observe(); last = time }
            when (value and 3) {
                0 -> { check(depth < path.size); path[depth++] = id }
                1 -> { check(depth > 0 && path[--depth] == id) }
                else -> error("Unsupported trace action")
            }
        }
        observe()
        maxGap = maxOf(maxGap, windowEnd - cursor)
        fun encoded(a: IntArray) = Bucket.entries.filter { a[it.ordinal] > 0 }
            .joinToString(",") { "${it.name}:${a[it.ordinal]}" }.ifEmpty { "none" }
        return "v$version;n=$n;gapUs=$maxGap;spanUs=${windowEnd - windowStart};specific=$specific;framework=$framework;" +
            "owner=${encoded(owners)};engine=${encoded(engine)}"
    }
}
