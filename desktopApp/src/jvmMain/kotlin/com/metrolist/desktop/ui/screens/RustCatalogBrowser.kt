package com.metrolist.desktop.ui.screens

import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import java.awt.BorderLayout
import java.awt.KeyboardFocusManager
import java.awt.Window
import java.awt.event.WindowAdapter
import java.awt.event.WindowEvent
import java.nio.file.Files
import java.nio.file.LinkOption.NOFOLLOW_LINKS
import java.nio.file.Path
import java.util.concurrent.Executors
import java.util.concurrent.Future
import java.util.concurrent.TimeUnit
import javax.swing.*
import kotlinx.serialization.json.*

internal data class CatalogView(
    val kind: String = "catalogs",
    val catalog: String = "",
    val id: String = "",
    val offset: Int = 0,
)

internal data class CatalogRow(
    val key: String,
    val id: String,
    val title: String,
    val detail: String,
)

internal data class CatalogPage(val rows: List<CatalogRow>, val more: Boolean)

internal class CatalogEngine(private val binary: String, private val directory: String) {
    fun sessionProcess():Process {
        val b=Path.of(binary);val d=Path.of(directory)
        require(b.isAbsolute && Files.isRegularFile(b,NOFOLLOW_LINKS) && Files.isExecutable(b) && d.isAbsolute && Files.isDirectory(d,NOFOLLOW_LINKS))
        return ProcessBuilder(b.toString(),"bridge-app-session-v1").apply {environment().clear();environment()["KAKALIST_LIBRARY_DIR"]=d.toString();redirectError(ProcessBuilder.Redirect.DISCARD)}.start()
    }
    fun call(protocol:String,request:JsonObject):JsonObject{
        require(protocol=="bridge-catalog-v1" || protocol=="bridge-offline-deck-v1")
        val b = Path.of(binary)
        val d = Path.of(directory)
        require(
            b.isAbsolute &&
                d.isAbsolute &&
                Files.isRegularFile(b, NOFOLLOW_LINKS) &&
                Files.isExecutable(b) &&
                Files.isDirectory(d, NOFOLLOW_LINKS)
        )
        val p =
            ProcessBuilder(b.toString(),protocol)
                .apply {
                    environment().clear()
                    environment()["KAKALIST_LIBRARY_DIR"] = d.toString()
                    redirectError(ProcessBuilder.Redirect.DISCARD)
                }
                .start()
        val reader =
            Executors.newSingleThreadExecutor { r ->
                Thread(r, "catalog-output").apply { isDaemon = true }
            }
        try {
            val bytes =
                reader.submit<ByteArray> {
                    p.inputStream.use { it.readNBytes(3 * 1024 * 1024 + 1) }
                }
            p.outputStream.use {it.write(request.toString().toByteArray(Charsets.UTF_8))}
            check(p.waitFor(4, TimeUnit.SECONDS) && p.exitValue() == 0)
            val data = bytes.get(1, TimeUnit.SECONDS)
            require(data.size <= 3 * 1024 * 1024)
            val obj =
                Json.parseToJsonElement(data.decodeToString(throwOnInvalidSequence = true))
                    .jsonObject
            require(obj.getValue("v").jsonPrimitive.int == 1)
            return obj
        } finally {
            p.destroyForcibly()
            try {
                p.waitFor(1, TimeUnit.SECONDS)
            } finally {
                reader.shutdownNow()
            }
        }
    }
    fun page(q:CatalogView):CatalogPage {
        val obj=call("bridge-catalog-v1",buildJsonObject{put("v",1);put("kind",q.kind);put("catalog",q.catalog);put("id",q.id);put("offset",q.offset);put("limit",40)})
            val rows = obj.getValue("rows").jsonArray
            require(rows.size <= 40)
            return CatalogPage(
                rows.map {
                    val a = it.jsonArray
                    require(a.size == 4 && a.all { v -> v.jsonPrimitive.isString })
                    CatalogRow(
                        a[0].jsonPrimitive.content,
                        a[1].jsonPrimitive.content,
                        a[2].jsonPrimitive.content,
                        a[3].jsonPrimitive.content,
                    )
                },
                obj.getValue("more").jsonPrimitive.boolean,
            )
    }

}

@Composable
internal fun RustCatalogBrowserEntry() {
    val engine =
        remember {
            val b = System.getenv("KAKALIST_RUST_CATALOG_BIN")
            val d = System.getenv("KAKALIST_RUST_CATALOG_DIR")
            if (b.isNullOrBlank() || d.isNullOrBlank()) null else CatalogEngine(b, d)
        } ?: return
    TextButton(
        onClick = {
            SwingUtilities.invokeLater {
                RustCatalogBrowser(
                        KeyboardFocusManager.getCurrentKeyboardFocusManager().activeWindow,
                        engine,
                    )
                    .show()
            }
        }
    ) {
        Text("Browse Rust catalog")
    }
}

/** Modeless read-only companion of the existing desktop Library screen. All queries run off EDT. */
internal class RustCatalogBrowser(owner: Window?, private val engine: CatalogEngine) {
    val dialog = JDialog(owner, "Rust saved library")
    val list = JList<String>()
    val status = JLabel("Loading…")
    private val work =
        Executors.newSingleThreadExecutor { r ->
            Thread(r, "catalog-reader").apply { isDaemon = true }
        }
    private var job: Future<*>? = null
    private var ticket = 0
    private var rows = emptyList<CatalogRow>()
    private val history = ArrayDeque<CatalogView>()
    private var view = CatalogView()
    private val next = JButton("Next")
    private val prev = JButton("Previous")
    private val back = JButton("Back")
    private val drill = JButton("Open selection")
    private val tabs = JPanel()

    init {
        check(SwingUtilities.isEventDispatchThread())
        dialog.defaultCloseOperation = WindowConstants.DISPOSE_ON_CLOSE
        list.selectionMode = ListSelectionModel.SINGLE_SELECTION
        list.cellRenderer =
            DefaultListCellRenderer().apply { putClientProperty("html.disable", true) }
        val nav = JPanel()
        listOf(back, prev, next, drill).forEach(nav::add)
        val head = JPanel(BorderLayout())
        head.add(status, BorderLayout.NORTH)
        head.add(tabs, BorderLayout.SOUTH)
        dialog.add(head, BorderLayout.NORTH)
        dialog.add(JScrollPane(list))
        dialog.add(nav, BorderLayout.SOUTH)
        for (kind in listOf("playlists", "songs", "artists", "albums")) tabs.add(
            JButton(kind.replaceFirstChar { it.uppercase() }).apply {
                addActionListener { go(CatalogView(kind, view.catalog)) }
            }
        )
        back.addActionListener { if (history.isNotEmpty()) load(history.removeLast()) }
        next.addActionListener { load(view.copy(offset = view.offset + 40)) }
        prev.addActionListener { load(view.copy(offset = (view.offset - 40).coerceAtLeast(0))) }
        drill.addActionListener { openSelection() }
        list.addListSelectionListener { drill.isEnabled = list.selectedIndex in rows.indices }
        list.inputMap.put(KeyStroke.getKeyStroke("ENTER"), "open")
        list.actionMap.put(
            "open",
            object : AbstractAction() {
                override fun actionPerformed(e: java.awt.event.ActionEvent?) {
                    openSelection()
                }
            },
        )
        dialog.addWindowListener(
            object : WindowAdapter() {
                override fun windowClosed(e: WindowEvent?) {
                    ticket++
                    job?.cancel(true)
                    work.shutdownNow()
                }
            }
        )
        dialog.setSize(560, 380)
        dialog.setLocationRelativeTo(owner)
    }

    fun show() {
        dialog.isVisible = true
        load(CatalogView())
    }

    private fun go(v: CatalogView) {
        if (v == view) return
        if (history.size == 64) history.removeFirst()
        history.addLast(view)
        load(v)
    }

    internal fun openSelection() {
        val row = rows.getOrNull(list.selectedIndex) ?: return
        val v =
            when (view.kind) {
                "catalogs" -> CatalogView("playlists", row.id)
                "playlists" -> CatalogView("tracks", view.catalog, row.id)
                "albums" -> CatalogView("album-tracks", view.catalog, row.id)
                "artists",
                "song-artists" -> CatalogView("artist-songs", view.catalog, row.id)
                else -> CatalogView("song-artists", view.catalog, row.id)
            }
        go(v)
    }

    internal fun currentRows() = rows

    private fun load(request: CatalogView) {
        val token = ++ticket
        job?.cancel(true)
        view = request
        rows = emptyList()
        list.setListData(emptyArray<String>())
        status.text = "Loading…"
        tabs.isVisible = request.catalog.isNotEmpty()
        next.isEnabled = false
        prev.isEnabled = request.offset > 0
        back.isEnabled = history.isNotEmpty()
        drill.isEnabled = false
        job =
            work.submit {
                val res = runCatching { engine.page(request) }
                SwingUtilities.invokeLater {
                    if (ticket != token || !dialog.isDisplayable) return@invokeLater
                    val p = res.getOrNull()
                    if (p == null) {
                        status.text = "Catalog unavailable. Your original library has not changed."
                        return@invokeLater
                    }
                    rows = p.rows
                    list.setListData(
                        rows
                            .map {
                                it.title
                                    .map { c -> if (c.isISOControl()) ' ' else c }
                                    .joinToString("")
                            }
                            .toTypedArray()
                    )
                    status.text =
                        if (rows.isEmpty()) "No entries: " + request.kind
                        else
                            request.kind +
                                " · " +
                                (request.offset + 1) +
                                "–" +
                                (request.offset + rows.size)
                    next.isEnabled = p.more
                }
            }
    }
}
