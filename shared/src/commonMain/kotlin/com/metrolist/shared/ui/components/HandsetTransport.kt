package com.metrolist.shared.ui.components

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import com.metrolist.shared.generated.resources.Res
import com.metrolist.shared.generated.resources.loading
import org.jetbrains.compose.resources.stringResource
import com.metrolist.shared.ui.icons.MetrolistIcons

/** Three static thumb targets. No continuously moving pill, variable-width hit box or text duplication. */
@Composable
internal fun HandsetTransport(
    playing: Boolean, loading: Boolean, play: String, pause: String, previous: String, next: String,
    onPrevious: (() -> Unit)?, onToggle: () -> Unit, onNext: (() -> Unit)?, modifier: Modifier,
    focus: FocusRequester?, ink: Color,
) {
    Row(modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.Center) {
        @Composable fun Step(icon: ImageVector, label: String, action: (() -> Unit)?) {
            IconButton(onClick = { action?.invoke() }, enabled = action != null, modifier = Modifier.size(56.dp)) {
                Icon(icon, label, Modifier.size(33.dp), tint = if (action == null) ink.copy(alpha = 0.38f) else ink)
            }
        }
        Step(MetrolistIcons.Rounded.SkipPrevious, previous, onPrevious)
        Spacer(Modifier.width(10.dp))
        val loadingLabel = stringResource(Res.string.loading)
        val buttonInk = if (ink.luminance() > 0.179f) Color.Black else Color.White
        FilledIconButton(colors = IconButtonDefaults.filledIconButtonColors(containerColor = ink, contentColor = buttonInk), onClick = onToggle, modifier = Modifier.size(64.dp).then(if (loading) Modifier.semantics { stateDescription = loadingLabel } else Modifier).then(if (focus == null) Modifier else Modifier.focusRequester(focus))) {
            Box(contentAlignment = Alignment.Center) {
                if (loading) CircularProgressIndicator(modifier = Modifier.size(52.dp), color = buttonInk, strokeWidth = 2.dp)
                Icon(if (playing) MetrolistIcons.Rounded.Pause else MetrolistIcons.Rounded.PlayArrow,
                    if (playing) pause else play, Modifier.size(39.dp), tint = buttonInk)
            }
        }
        Spacer(Modifier.width(10.dp))
        Step(MetrolistIcons.Rounded.SkipNext, next, onNext)
    }
}
