package com.metrolist.shared.ui.player

import androidx.compose.foundation.clickable
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import com.metrolist.shared.ui.components.rememberTrackMarquee

@Composable
internal fun PlayerEditionTrackTitle(title: String, trackId: String?, active: Boolean, stationary: Boolean,
                                    style: TextStyle, color: Color, onAlbum: (() -> Unit)?) {
    val marquee = if (!stationary && trackId != null) rememberTrackMarquee(trackId, active, 3000L) else Modifier
    Text(title, style = if (stationary) style.copy(fontFamily = FontFamily.SansSerif) else style, color = color, fontWeight = FontWeight.Bold,
        maxLines = if (!stationary) 1 else if (LocalDensity.current.fontScale >= 1.2f) 3 else 2, softWrap = stationary, overflow = TextOverflow.Ellipsis,
        modifier = Modifier.clickable(enabled = onAlbum != null) { onAlbum?.invoke() }.then(marquee))
}
