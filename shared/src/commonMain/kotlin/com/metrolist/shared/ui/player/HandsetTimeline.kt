package com.metrolist.shared.ui.player

import androidx.compose.foundation.layout.*
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

/** A failed/unknown duration cannot be scrubbed. Never invent zero timestamps or a retry command. */
@Composable
internal fun HandsetTimeline(handset: Boolean, durationMs: Long, live: Boolean, failure: String?,
                             textColor: Color, timeline: @Composable () -> Unit) {
    when {
        handset && failure != null -> Text(failure, color = textColor, style = MaterialTheme.typography.bodyMedium,
            modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp).semantics { liveRegion = LiveRegionMode.Polite })
        !handset || live || durationMs > 0L -> timeline()
        else -> Spacer(Modifier.height(8.dp))
    }
}
