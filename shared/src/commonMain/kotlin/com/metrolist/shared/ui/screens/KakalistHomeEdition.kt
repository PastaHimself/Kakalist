package com.metrolist.shared.ui.screens

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.metrolist.shared.generated.resources.Res
import com.metrolist.shared.generated.resources.app_name
import com.metrolist.shared.generated.resources.home
import com.metrolist.shared.generated.resources.home_spotlight
import com.metrolist.shared.generated.resources.library
import com.metrolist.shared.model.*
import com.metrolist.shared.ui.components.images.AsyncImage
import org.jetbrains.compose.resources.stringResource

internal data class HomeCover(val item: YTItem, val source: String, val speedDial: Boolean)

/** A preview of the visible catalog, not a second recommender or a claim about listening history. */
internal fun homeEditionCovers(shelves: List<HomeShelf>, enabled: (YTItem) -> Boolean): List<HomeCover> {
    val result = mutableListOf<HomeCover>()
    val seen = mutableSetOf<String>()
    // One representative from each visible shelf first: do not mirror the first three Speed Dial cells.
    // The second pass fills sparse catalogs, without walking an arbitrarily large offline feed.
    val candidates = shelves.take(4).filter { it.style != HomeShelfStyle.MOOD_AND_GENRES }
    for (firstPerShelf in listOf(true, false)) {
        for (shelf in candidates) {
            for (item in shelf.items.take(12)) {
                if (item is SongItem && item.isVideoSong) continue
                if ((item !is SongItem && item !is AlbumItem) || item.isUnavailable ||
                    !enabled(item) || !seen.add(canonicalHomeItemId(item))) continue
                result += HomeCover(item, shelf.headerTitle ?: shelf.title, shelf.style == HomeShelfStyle.SPEED_DIAL)
                if (result.size == 3) return result
                if (firstPerShelf) break
            }
        }
    }
    return result
}

@Composable
fun KakalistHomeMasthead(onLibrary: () -> Unit) {
    val c = MaterialTheme.colorScheme
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp).padding(top = 12.dp)) {
        Text(stringResource(Res.string.app_name), style = MaterialTheme.typography.labelLarge,
            color = c.onSurfaceVariant, letterSpacing = 1.5.sp)
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(stringResource(Res.string.home), Modifier.weight(1f).semantics { heading() },
                style = MaterialTheme.typography.displaySmall, fontWeight = FontWeight.Bold,
                color = c.onSurface, letterSpacing = (-1).sp)
            TextButton(onClick = onLibrary, modifier = Modifier.heightIn(min = 48.dp)) {
                Text(stringResource(Res.string.library))
            }
        }
        HorizontalDivider(color = c.outlineVariant)
    }
}

@Composable
internal fun KakalistHomeCoverRail(covers: List<HomeCover>, onClick: (HomeCover) -> Unit, onLongClick: ((YTItem) -> Unit)?) {
    if (covers.isEmpty()) return
    val scheme = MaterialTheme.colorScheme
    val dark = scheme.surface.luminance() < 0.5f
    Column(Modifier.fillMaxWidth().padding(vertical = 8.dp)) {
        Text(stringResource(Res.string.home_spotlight), Modifier.padding(horizontal = 16.dp).semantics { heading() },
            style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold, color = scheme.onSurface)
        Spacer(Modifier.height(10.dp))
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val cardWidth = (maxWidth * 0.66f).coerceIn(136.dp, 350.dp).coerceAtMost((maxWidth - 32.dp).coerceAtLeast(1.dp))
            LazyRow(contentPadding = PaddingValues(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                itemsIndexed(covers, key = { _, cover -> canonicalHomeItemId(cover.item) }) { index, cover ->
                    val item = cover.item
                    Column(Modifier.width(cardWidth).clip(RoundedCornerShape(14.dp)).combinedClickable(
                        role = Role.Button, onClick = { onClick(cover) }, onLongClick = onLongClick?.let { { it(item) } },
                    )) {
                        val (base, line) = if (index % 2 == 0) {
                            if (dark) Color(0xFF163D40) to Color(0xFF84E1C2) else Color(0xFFD8EEE2) to Color(0xFF235E54)
                        } else {
                            if (dark) Color(0xFF3C2E48) to Color(0xFFDFB6DD) else Color(0xFFF4E4F0) to Color(0xFF754569)
                        }
                        // A graphic sleeve when a track has no image or its image is still loading.
                        Box(Modifier.fillMaxWidth().aspectRatio(1.27f).clip(RoundedCornerShape(14.dp)).background(base)) {
                            Canvas(Modifier.matchParentSize()) {
                                val center = Offset(size.width * 0.74f, size.height * 0.65f)
                                for (i in 1..5) drawCircle(line, size.height * i * 0.21f, center, style = Stroke(width = 1.6.dp.toPx()))
                                drawCircle(line, size.height * 0.085f, center)
                            }
                            if (!item.thumbnail.isNullOrBlank()) {
                                // Shares Android Home's scoped static loading policy and bounded thumbnail cache.
                                AsyncImage(url = item.thumbnail, modifier = Modifier.matchParentSize())
                            }
                        }
                        Column(Modifier.padding(start = 2.dp, end = 2.dp, top = 7.dp, bottom = 3.dp)) {
                            Text(cover.source, color = scheme.onSurfaceVariant, style = MaterialTheme.typography.labelMedium,
                                maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(item.title, color = scheme.onSurface, style = MaterialTheme.typography.titleLarge,
                                fontWeight = FontWeight.SemiBold, maxLines = 2, overflow = TextOverflow.Ellipsis)
                            val artists = when (item) { is SongItem -> item.artists; is AlbumItem -> item.artists; else -> emptyList() }
                            if (artists.isNotEmpty()) Text(artists.joinToString { it.name }, color = scheme.onSurfaceVariant,
                                style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
            }
        }
    }
}
