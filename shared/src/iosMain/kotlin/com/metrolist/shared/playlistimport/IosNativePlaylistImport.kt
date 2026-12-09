package com.metrolist.shared.playlistimport

/**
 * The UI still applies platform-specific importableTracks policy immediately after this returns.
 */
internal fun prepareIosPlaylistFile(
    text: String,
    name: String,
    title: String,
    source: String,
): ImportedPlaylistData =
    prepareWithNativeRecords(text, name, title, source, { null }) { iosNativeRecords(text) }
