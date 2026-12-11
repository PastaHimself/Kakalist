package com.metrolist.shared.ui.components

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.heightIn
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.semantics.Role
import com.metrolist.shared.generated.resources.Res
import com.metrolist.shared.generated.resources.expand
import com.metrolist.shared.generated.resources.collapse
import org.jetbrains.compose.resources.stringResource
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Snackbar
import androidx.compose.material3.SnackbarData
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

@Composable
fun DynamicNotificationPill(
    snackbarData: SnackbarData,
    modifier: Modifier = Modifier,
    quietPlayer: Boolean = false,
) {
    if (quietPlayer && snackbarData.visuals.actionLabel == null && !snackbarData.visuals.withDismissAction) {
        // Keep the entire reason in accessibility semantics even if the visual text must truncate.
        var expanded by remember(snackbarData) { mutableStateOf(false) }
        var clipped by remember(snackbarData) { mutableStateOf(false) }
        androidx.compose.material3.Surface(
            modifier = modifier.widthIn(max = 360.dp),
            // Player artwork can be dark even when the app theme is light. Never flash an inverse-white panel.
            color = Color(0xFF273435),
            contentColor = Color(0xFFF1F6F4),
            shape = RoundedCornerShape(12.dp),
            border = androidx.compose.foundation.BorderStroke(1.dp, Color(0xFF596B68)),
        ) {
            androidx.compose.material3.Text(snackbarData.visuals.message,
                modifier = Modifier.then(if (clipped || expanded) Modifier.heightIn(min = 48.dp).clickable(
                    role = Role.Button, onClickLabel = stringResource(if (expanded) Res.string.collapse else Res.string.expand),
                ) { expanded = !expanded } else Modifier).padding(horizontal = 14.dp, vertical = 9.dp),
                style = MaterialTheme.typography.bodyMedium, maxLines = if (expanded) Int.MAX_VALUE else 2,
                onTextLayout = { if (!expanded) clipped = it.hasVisualOverflow },
                overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
        }
        return
    }
    Snackbar(
        snackbarData = snackbarData,
        modifier =
            modifier
                .padding(horizontal = 16.dp)
                .widthIn(min = 120.dp, max = 400.dp)
                .wrapContentWidth(),
        actionOnNewLine = true,
        shape = RoundedCornerShape(24.dp),
        containerColor = MaterialTheme.colorScheme.inverseSurface,
        contentColor = MaterialTheme.colorScheme.inverseOnSurface,
        actionColor = MaterialTheme.colorScheme.inversePrimary,
    )
}
