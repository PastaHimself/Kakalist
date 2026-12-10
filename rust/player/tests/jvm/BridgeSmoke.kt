package com.metrolist.desktop.playlistimport

import com.metrolist.shared.playlistimport.M3uRecords
import java.io.ByteArrayInputStream
import java.io.DataInputStream
import java.io.File
import java.nio.charset.StandardCharsets
import java.nio.file.Files

/** Compile with the actual common Kotlin parser and JVM subprocess client, not a toy reimplementation. */
fun main(args: Array<String>) {
    val bin = File(args.single()).canonicalFile
    val tmp = Files.createTempDirectory("kakalist-jvm-bridge").toFile()
    try {
        val file = tmp.resolve("playlist with spaces.m3u8")
        val text = buildString {
            appendLine("#EXTM3U")
            appendLine("#METROLIST:TITLE-ONLY")
            appendLine("#EXTINF:1,Title - not an artist")
            appendLine("x.wav")
            appendLine("#METROLIST:ARTIST-LENGTH:6")
            appendLine("#EXTINF:-1,😀 - A - Song")
            appendLine("x.wav")
            for (label in listOf("普通 - เพลง", "Singer – Track", "Singer : Song", "'Title' by Artist", "Title by Artist", "Ⅳ. Song", "A | B", "A — B", "\"name\"", "4:44", "emoji 🐻", "Track by X by Y")) {
                appendLine("#EXTINF:2.5,$label")
                appendLine("déjà/音.wav")
            }
            // Differential matrix covers empty/partial/paired/nested quotes and Unicode whitespace.
            for (left in listOf("Song", "'Song", "'Song'", "''Song''", "“a by b”", "''", " ”Only” ", "題", "😀")) {
                for (sep in listOf(" - ", " by ", " BY ", "\tBy\t", "\u00a0by\u00a0", " – ", " : ", " | ")) {
                    for (right in listOf("A", "””,", "X by Y", "猫")) {
                        appendLine("#EXTINF:3,$left$sep$right")
                        appendLine("test.wav")
                    }
                }
            }
            appendLine("#EXTINF:-1,")
            appendLine("https://youtu.be/dQw4w9WgXcQ")
            appendLine("bare-file.mp3")
        }
        val baseline = mutableListOf<RustPlaylistClient.Record>()
        M3uRecords.forEach(text) { r, m -> baseline += RustPlaylistClient.Record(r, m) }
        for ((bytes, encoding) in listOf(
            text.toByteArray() to "utf8",
            (byteArrayOf(-17,-69,-65) + text.replace("\n","\r\n").toByteArray()) to "utf8bom",
            (byteArrayOf(-1,-2) + text.toByteArray(StandardCharsets.UTF_16LE)) to "utf16le",
            (byteArrayOf(-2,-1) + text.toByteArray(StandardCharsets.UTF_16BE)) to "utf16be",
        )) {
            file.writeBytes(bytes)
            val native = RustPlaylistClient.read(bin,file)
            check(native == baseline) { "mismatch for $encoding: ${baseline.zip(native).filter { it.first != it.second }}" }
        }
        check(RustPlaylistClient.configured(file, null)==null)
        check(RustPlaylistClient.configured(file, bin.path)==bin)
        check(RustPlaylistClient.configured(tmp.resolve("input.json"), "not-an-executable")==null)
        check(runCatching { RustPlaylistClient.configured(file, "relative") }.isFailure)
        // Never accept partial counts, wrong protocol, invalid markers, malformed UTF-8 or trailing bytes.
        val good = byteArrayOf(75,75,77,51,85,1,13,10,0,0,0,1,0,0,0,1,97,0)
        for (bad in listOf(good.copyOf(5),good.clone().apply { this[5]=2 },good.clone().apply { this[17]=2 },good.clone().apply { this[16]=-1 },good.clone().apply { this[12]=127 },good+byteArrayOf(0))) {
            check(runCatching { RustPlaylistClient.decode(DataInputStream(ByteArrayInputStream(bad))) }.isFailure)
        }
        file.writeBytes(byteArrayOf(-1,-2,9));check(runCatching { RustPlaylistClient.read(bin,file) }.isFailure)
        if (File("/bin/sh").canExecute()) {
            val slow = tmp.resolve("slow test executable")
            slow.writeText("#!/bin/sh\nexec sleep 8\n")
            check(slow.setExecutable(true))
            val failure = runCatching { RustPlaylistClient.read(slow, file, 1) }.exceptionOrNull()
            check(failure?.message?.contains("timed out") == true)
            val reject = tmp.resolve("reject test executable")
            reject.writeText("#!/bin/sh\nprintf 'KKM3U\\001\\r\\n\\000\\000\\000\\000'\nexit 2\n")
            check(reject.setExecutable(true))
            check(runCatching { RustPlaylistClient.read(reject, file) }.isFailure)
        }
        println("PASS: Kotlin and Rust agreed on ${baseline.size} ordered records × 4 encodings; opt-in gating, invalid input and protocol framing verified")
    } finally {tmp.deleteRecursively()}
}
