package com.metrolist.desktop.ui.screens

import java.awt.Component
import java.awt.Container
import java.nio.file.Files
import java.nio.file.Path
import java.security.MessageDigest
import java.util.concurrent.FutureTask
import javax.swing.JButton
import javax.swing.SwingUtilities
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

class DesktopRustCatalogBrowserTest {
    private fun <T> edt(fn: () -> T): T {
        val task = FutureTask<T> { fn() }
        SwingUtilities.invokeAndWait(task)
        return task.get()
    }

    private fun await(fn: () -> Boolean) {
        val end = System.nanoTime() + 8_000_000_000
        while (!edt(fn)) {
            if (System.nanoTime() > end) fail("Timed out waiting for native catalog view")
            Thread.sleep(25)
        }
    }

    private fun button(c: Component, text: String): JButton? =
        if (c is JButton && c.text == text) c
        else (c as? Container)?.components?.firstNotNullOfOrNull { button(it, text) }

    @Test
    fun actualLibraryBrowserShowsSanitizedDuplicateOccurrencesAcrossRestart() {
        val bin = System.getenv("KAKALIST_TEST_CATALOG_BIN")
        val dir = System.getenv("KAKALIST_TEST_CATALOG_DIR")
        assumeTrue("requires isolated synthetic profile and Xvfb", bin != null && dir != null)
        val engine = CatalogEngine(requireNotNull(bin), requireNotNull(dir))
        val file = Path.of(dir, "room-demo.sqlite")
        fun digest() = MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(file))
        val before = digest()
        repeat(2) {
            val browser = edt { RustCatalogBrowser(null, engine).also { it.show() } }
            fun keys() = browser.currentRows().map { it.key }
            fun openFirst() {
                edt {
                    browser.list.selectedIndex = 0
                    button(browser.dialog, "Open selection")!!.doClick()
                }
            }
            try {
                await { keys() == listOf("demo") }
                openFirst()
                await { browser.currentRows().map { it.title } == listOf("Saved 🌲") }
                openFirst()
                await { keys() == listOf("11", "22", "55") }
                assertEquals(
                    listOf("曲 🎵", "Second", "曲 🎵"),
                    edt { browser.currentRows().map { it.title } },
                )
                openFirst()
                await { keys() == listOf("b", "a") }
                edt { button(browser.dialog, "Back")!!.doClick() }
                await { keys() == listOf("11", "22", "55") }
                edt { button(browser.dialog, "Albums")!!.doClick() }
                await { keys() == listOf("al", "direct") }
                openFirst()
                await { keys() == listOf("s4") }
            } finally {
                edt { browser.dialog.dispose() }
            }
        }
        assertArrayEquals(before, digest())
    }

    @Test
    fun closingBrowserReapsBlockedNativeReaderAndDoesNotInheritCredentials() {
        val profile = System.getenv("KAKALIST_TEST_CATALOG_DIR")
        assumeTrue("requires isolated Xvfb and synthetic profile", !profile.isNullOrBlank())
        val dir = Files.createTempDirectory("kakalist-blocked-catalog")
        val bin = dir.resolve("fake-native")
        val pid = dir.resolve("pid")
        try {
            // A controllable test double only for the blocking/cancel boundary; no real
            // credentials.
            Files.writeString(
                bin,
                "#!/bin/sh\n[ -z \"\$HOME\$KAKALIST_TEST_CATALOG_DIR\$KAKALIST_TEST_CATALOG_BIN\$GITHUB_TOKEN\" ] || exit 2\nprintf '%s' \"$$\" > '" +
                    pid +
                    "'\nexec /bin/sleep 30\n",
            )
            Files.setPosixFilePermissions(
                bin,
                java.nio.file.attribute.PosixFilePermissions.fromString("rwx------"),
            )
            val win = edt {
                RustCatalogBrowser(null, CatalogEngine(bin.toString(), requireNotNull(profile)))
                    .also { it.show() }
            }
            try {
                await { Files.exists(pid) && Files.size(pid) > 0 }
                val id = Files.readString(pid).toLong()
                edt { win.dialog.dispose() }
                await { ProcessHandle.of(id).map { !it.isAlive }.orElse(true) }
            } finally {
                edt { win.dialog.dispose() }
            }
        } finally {
            Files.deleteIfExists(pid)
            Files.deleteIfExists(bin)
            Files.deleteIfExists(dir)
        }
    }
}
