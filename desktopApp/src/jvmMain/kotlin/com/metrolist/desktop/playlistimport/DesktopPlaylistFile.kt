package com.metrolist.desktop.playlistimport

import com.metrolist.shared.playlistimport.ImportedPlaylistData
import com.metrolist.shared.playlistimport.UniversalPlaylistParser
import com.metrolist.shared.playlistimport.readPlaylistText
import java.io.File

/** Blocking IO: call on Dispatchers.IO. Default and all non-M3U formats retain Kotlin. */
internal fun prepareDesktopPlaylistFile(
    file: File,
    source: String,
    engineSetting: String? = System.getenv("KAKALIST_RUST_PLAYLIST_BIN"),
    resolveLocalReference: (String) -> String?,
): ImportedPlaylistData {
    val binary = RustPlaylistClient.configured(file, engineSetting)
    if (binary == null) {
        val content = file.inputStream().use(::readPlaylistText)
        return UniversalPlaylistParser.prepareFile(content, file.name, file.nameWithoutExtension, source, resolveLocalReference)
    }
    val tracks = RustPlaylistClient.read(binary, file).mapNotNull {
        UniversalPlaylistParser.fromM3uRecord(it.reference, it.label, resolveLocalReference)
    }
    return ImportedPlaylistData(title = file.nameWithoutExtension, source = source, tracks = tracks)
}
