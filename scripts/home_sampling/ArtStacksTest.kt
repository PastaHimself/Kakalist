package com.metrolist.android.perf

import java.nio.ByteBuffer
import java.nio.ByteOrder
import org.junit.Assert.*
import org.junit.Test

class ArtStacksTest {
    private fun trace(v: Int = 3, clock: String = if (v == 3) "dual" else "wall",
        corrupt: String = ""): ByteArray {
        val records = listOf(
            Triple(0, 0, 2000), // thread 0, method 0: valid first encoded IDs
            Triple(0, 4, 5000),
            Triple(0, 8, 5000),
            Triple(0, if (corrupt == "exit") 5 else 9, 10000),
            Triple(0, 5, 10000),
            Triple(0, 12, 10000),
            Triple(0, 16, if (corrupt == "time") 9000 else 10000),
            Triple(0, 17, 15000),
            Triple(0, 13, 15000),
            Triple(0, 20, 20000),
            Triple(0, 21, 22000),
            Triple(1, 4, 9000), // unrelated worker
        )
        val size = if (v == 3) 14 else 10
        val buf = ByteBuffer.allocate(32 + records.size * size).order(ByteOrder.LITTLE_ENDIAN)
        buf.putInt(0x574f4c53).putShort(v.toShort()).putShort(32).putLong(10000000)
        if (v == 3) buf.putShort(size.toShort())
        buf.position(32)
        for ((tid, id, us) in records) {
            buf.putShort(tid.toShort()).putInt(id)
            if (v == 3) buf.putInt(us / 2)
            buf.putInt(us)
        }
        val header = "*version\n$v\ndata-file-overflow=${corrupt == "overflow"}\nclock=$clock\n" +
            "elapsed-time-usec=500000\nnum-method-calls=${records.size}\nvm=art\npid=111\n" +
            "*threads\n0\tmain\n1\t${if(corrupt == "main") "main" else "other"}\n*methods\n" +
            "0\tandroid.app.ActivityThread\tmain\t()V\tActivityThread.java\n" +
            "0x4\tcom.metrolist.shared.ui.components.ChipShelfKt\tChipShelf\t()V\tChipShelf.kt\n" +
            "0x8\tandroidx.compose.ui.text.Paragraph\tlayout\t()V\tText.kt\n" +
            "0xc\tcom.metrolist.shared.ui.components.YTItemCardsKt\tYTListItem\t()V\tOther.kt\n" +
            "0x10\tandroidx.compose.runtime.Composer\tstartGroup\t()V\tOther.kt\n" +
            "0x14\tprivate.synthetic.Secret\tsecretName\t()V\tOther.kt\n*end\n"
        return header.toByteArray() + buf.array()
    }

    private fun decode(bytes: ByteArray, offset: Long = 0) = ArtStacks.decode(bytes,
        9999000 + offset, 10002000 + offset, 10003000 + offset, 10021000 + offset, 10510000 + offset)

    @Test fun v3GroupsSameTickAndSkipsWorker() {
        assertEquals("v3;n=4;gapUs=5000;spanUs=18000;specific=2;framework=2;owner=chip:1,song:1,other:2;engine=text:1,compose:1,other:2",
            decode(trace()))
    }
    @Test fun v2WallOnly() = assertTrue(decode(trace(v=2)).startsWith("v2;n=4;"))
    @Test fun neverOutputsRawNames() {
        val reply = decode(trace())
        for (s in listOf("private", "secretName", "111", "android", "Text.kt", "main")) assertFalse(s in reply)
    }
    @Test fun rejectsUnsupportedClockAndFormat() {
        for (bad in listOf(trace(2, "thread-cpu"), trace(3, "wall"), trace(4), trace(5))) {
            assertTrue(runCatching { decode(bad) }.isFailure)
        }
    }
    @Test fun rejectsCorruptStackClockOverflowAndWrongThread() {
        for (failure in listOf("exit", "time", "overflow", "main")) {
            assertTrue(failure, runCatching { decode(trace(corrupt = failure)) }.isFailure)
        }
    }
    @Test fun rejectsTruncatedAndMisaligned() {
        assertTrue(runCatching { decode(trace().dropLast(1).toByteArray()) }.isFailure)
        assertTrue(runCatching { decode(trace(), 9000000) }.isFailure)
        assertTrue(runCatching { decode(trace().copyOf(23)) }.isFailure)
    }
}
