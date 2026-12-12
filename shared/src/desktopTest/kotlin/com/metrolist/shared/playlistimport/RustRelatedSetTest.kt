package com.metrolist.shared.playlistimport

import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.file.Files
import java.nio.file.attribute.PosixFilePermissions
import java.security.MessageDigest
import kotlin.test.*
import org.junit.Assume.assumeTrue

/** Runs against the actual saved-set JNI, including playback selection, not a mock store. */
class RustRelatedSetTest {
    private val lib = System.getenv("KAKALIST_TEST_PLAYLIST_JNI")

    private fun sha(bytes: ByteArray) =
        MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }

    private inner class Store(val root: File) {
        val media = root.resolve("media").apply { mkdir() }
        fun copy(bytes: ByteArray): String {
            val name = sha(bytes) + ".wav"
            media.resolve(name).writeBytes(bytes)
            return name
        }
        fun clip(n: Int) = copy(
            ByteBuffer.allocate(16428).order(ByteOrder.LITTLE_ENDIAN).apply {
                put("RIFF".toByteArray()).putInt(16420).put("WAVEfmt ".toByteArray())
                putInt(16).putShort(1).putShort(1).putInt(16000).putInt(32000)
                putShort(2).putShort(16).put("data".toByteArray()).putInt(16384)
                repeat(8192) { putShort(((it * (n + 1)) % 1024).toShort()) }
            }.array(),
        )
        fun save(number: Int, vararg names: String): String {
            val manifest = number.toString(16).padStart(32, '0') + ".m3u"
            media.resolve(manifest).writeText(names.joinToString("\n", postfix = "\n"))
            return assertNotNull(RustOfflineSessionNative.open(root, manifest, 0, lib)).use { it.snapshot }
        }
        fun related(id: String, seed: Int = 0) = assertNotNull(RustOfflineSessionNative.related(root, id, seed, lib))
        fun resolve(id: String, seed: Int, pick: RustOfflineSessionNative.Companion.Pairing): String {
            assertTrue(RustOfflineSessionNative.isCurrent(root, id, seed, pick, lib))
            return assertNotNull(RustOfflineSessionNative.open(root, "snapshot:" + pick.set, pick.occurrence, lib)).use {
                assertEquals(pick.occurrence, it.index)
                it.names[it.index]
            }
        }
    }

    private fun withStore(test: Store.() -> Unit) {
        assumeTrue(!lib.isNullOrBlank())
        val temp = Files.createTempDirectory("related-test-").toFile()
        try {
            val root = temp.resolve("kakalist-offline-v1")
            Files.createDirectory(root.toPath(), PosixFilePermissions.asFileAttribute(PosixFilePermissions.fromString("rwx------")))
            Store(root).test()
        } finally {
            temp.deleteRecursively()
        }
    }

    @Test
    fun membershipIsExactReadOnlyDeduplicatedAndSupportsOptOut() = withStore {
        val (a, b, c, d, e) = (0..4).map(::clip)
        val current = save(1, a, b, a)
        save(2, d, e)
        assertTrue(related(current).picks.isEmpty())
        save(3, a, c, c, d)
        save(4, d, a, c) // same membership does not inflate support
        save(5, b, a, e, c)
        val snapshot = assertNotNull(RustOfflineSessionNative.open(root, "snapshot:" + current, 2, lib))
        snapshot.use {
            assertTrue(it.opened(512))
            assertTrue(it.sample(250, true))
            val cursor = root.resolve("player-session-v1")
            val before = cursor.readBytes()
            assertEquals(listOf(2, 1, 1), related(current, 2).picks.map { row -> row.support })
            assertEquals(2, it.index)
            assertContentEquals(before, cursor.readBytes())
        }
        val picks = related(current, 2).picks
        val names = picks.map { resolve(current, 2, it) }
        assertEquals(c, names.first())
        assertEquals(setOf(c, d, e), names.toSet())
        assertNull(RustOfflineSessionNative.related(root, "../", 0, lib))
        assertNull(RustOfflineSessionNative.related(root, current, 3, lib))
        try {
            Thread.currentThread().interrupt()
            assertNull(RustOfflineSessionNative.related(root, current, 0, lib))
        } finally {
            Thread.interrupted()
        }
        assertEquals(names, related(current, 2).picks.map { resolve(current, 2, it) })
    }

    @Test
    fun changedOrMissingMediaCannotRedirectTheTap() = withStore {
        val (a, b, c, d) = (0..3).map(::clip)
        val current = save(1, a, b)
        val target = save(2, a, c, d)
        val pick = related(current).picks.first()
        assertEquals(c, resolve(current, 0, pick))
        assertEquals(target, save(2, a, d, c)) // same path, different occurrence
        assertFalse(RustOfflineSessionNative.isCurrent(root, current, 0, pick, lib))
        val next = related(current).picks.first()
        assertEquals(d, resolve(current, 0, next))
        media.resolve(c).delete() // a different missing item invalidates the entire destination
        assertFalse(RustOfflineSessionNative.isCurrent(root, current, 0, next, lib))
        assertTrue(related(current).picks.isEmpty())
        media.resolve(b).delete()
        assertNull(RustOfflineSessionNative.related(root, current, 0, lib))
    }

    @Test
    fun snapshotAndResultCapsAreStable() = withStore {
        val seed = clip(0)
        val current = save(0, seed)
        for (i in 1..66) save(i, seed, clip(i))
        val page = related(current)
        assertTrue(page.partial)
        assertEquals(6, page.picks.size)
        assertEquals(6, page.picks.map { it.set }.distinct().size)
        assertEquals(page.picks.map { it.set }.sorted(), related(current).picks.map { it.set })
    }

    @Test
    fun optInPinnedCc0OriginalsCanBeResolvedWithoutProviderRequests() = withStore {
        val dir = System.getenv("KAKALIST_TEST_CC0_WAV_DIR")
        assumeTrue(!dir.isNullOrBlank())
        val (a, b, c, d, e) = listOf(
            "battle_rocky_cliffs.wav" to "c9bbb85505b3255d9946f671a54fdd8d2a4851560b7419bfe334f42a78698e77",
            "levelmusicloop-tigrun.wav" to "e3401d8b1362a82c1c08f4865362ca0a45f4854ab80f0595c9e1b2ef599ccb16",
            "menumusicloop-tiggo.wav" to "f89e8f6a68e2e21dde012e4d6b619dd628231f2598dc5206614b4b3974d1fd7a",
            "once_upon_a_time_loop.wav" to "66abcb1d02c143df7867e555fc093ec04c8cf7894a8963fe522572ebac4a7a24",
            "space_ranger_seamless_loop.wav" to "b7af8f7ca80958bcc79cb49faac128cd85093e484b8a42e661c2cda623a6521c",
        ).map { (file, hash) ->
            copy(File(requireNotNull(dir), file).readBytes()).also { assertEquals(hash + ".wav", it) }
        }
        val source = save(1, a, b)
        save(2, a, c, d)
        save(3, e, a, c)
        val picked = related(source).picks.map { resolve(source, 0, it) }
        assertEquals(c, picked.first())
        assertEquals(setOf(c, d, e), picked.toSet())
        assertTrue(related(source, 1).picks.isEmpty())
    }
}
