package com.metrolist.shared.playlistimport

internal const val M3U_LITERAL_TITLE_COMMENT = "#METROLIST:TITLE-ONLY"
internal const val M3U_ARTIST_LENGTH_COMMENT_PREFIX = "#METROLIST:ARTIST-LENGTH:"
internal const val M3U_ARTIST_TITLE_SEPARATOR = " - "

/** The existing Kotlin M3U parser, independent of URL resolution and persistence. */
internal object M3uRecords {
    fun forEach(text: String, emit: (String, Pair<String, String>?) -> Unit) {
        var pendingInfo: Pair<String, String>? = null
        var literalNextLabel = false
        var nextArtistLength: Int? = null
        for (line in text.lineSequence()) {
            // Artist length belongs to the immediately following EXTINF, not later tracks.
            val artistLength = nextArtistLength
            nextArtistLength = null
            val trimmed = line.trim()
            if (trimmed.isBlank()) continue
            if (trimmed.startsWith("#EXTINF:", ignoreCase = true)) {
                pendingInfo =
                    trimmed
                        .substringAfter(',')
                        .trim()
                        .takeIf { ',' in trimmed && it.isNotBlank() }
                        ?.let { label ->
                            if (literalNextLabel) "" to label else splitM3uDisplayLabel(label, artistLength)
                        }
                literalNextLabel = false
                continue
            }
            if (trimmed.startsWith(M3U_ARTIST_LENGTH_COMMENT_PREFIX)) {
                nextArtistLength = trimmed.removePrefix(M3U_ARTIST_LENGTH_COMMENT_PREFIX).toIntOrNull()
                continue
            }
            if (trimmed == M3U_LITERAL_TITLE_COMMENT) {
                literalNextLabel = true
                continue
            }
            if (trimmed.startsWith("#")) continue

            val suppliedInfo = pendingInfo
            pendingInfo = null
            literalNextLabel = false
            emit(trimmed, suppliedInfo)
        }
    }

    internal fun splitM3uDisplayLabel(
        label: String,
        artistLength: Int? = null,
    ): Pair<String, String> {
        val separator = M3U_ARTIST_TITLE_SEPARATOR
        if (artistLength != null && artistLength in 1 until label.length - separator.length &&
            label.startsWith(separator, startIndex = artistLength)
        ) {
            return label.substring(0, artistLength).trim() to label.substring(artistLength + separator.length).trim()
        }
        return splitArtistAndTitleOn(label, separator) ?: splitArtistAndTitle(label)
    }

    internal fun splitArtistAndTitle(line: String): Pair<String, String> {
        val trimmed = line.trim()
        val byMatch = Regex("""^(?:["'“](.+?)["'”]|(.+?))\s+by\s+(.+)$""", RegexOption.IGNORE_CASE).find(trimmed)
        if (byMatch != null) {
            val title = (byMatch.groups[1]?.value ?: byMatch.groups[2]?.value).orEmpty().trim()
            val artist =
                byMatch.groups[3]
                    ?.value
                    .orEmpty()
                    .trim()
            if (title.isNotBlank() && artist.isNotBlank()) return artist to title
        }
        for (separator in listOf(" - ", " – ", " — ", " : ", " | ")) {
            splitArtistAndTitleOn(trimmed, separator)?.let { return it }
        }
        return "" to trimmed.trim('"', '\'', '“', '”')
    }

    private fun splitArtistAndTitleOn(
        line: String,
        separator: String,
    ): Pair<String, String>? {
        val index = line.indexOf(separator)
        if (index <= 0 || index + separator.length >= line.length) return null
        return line.substring(0, index).trim().trim('"', '\'', '“', '”') to
            line.substring(index + separator.length).trim().trim('"', '\'', '“', '”')
    }
}
