/**
 * Metrolist Project (C) 2026
 * Licensed under GPL-3.0 | See git history for contributors
 *
 * Expressive design: ported from Expressive's MiniPlayerContentInternal.
 */

package com.metrolist.shared.ui.design.expressive.components

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.metrolist.shared.generated.resources.Res
import com.metrolist.shared.generated.resources.add_to_favorites
import com.metrolist.shared.generated.resources.add_to_playlist
import com.metrolist.shared.generated.resources.loading
import com.metrolist.shared.generated.resources.mini_player_subscribe_artist
import com.metrolist.shared.generated.resources.mini_player_unsubscribe_artist
import com.metrolist.shared.generated.resources.next
import com.metrolist.shared.generated.resources.pause
import com.metrolist.shared.generated.resources.play
import com.metrolist.shared.generated.resources.previous
import com.metrolist.shared.generated.resources.remove_from_favorites
import com.metrolist.shared.model.SongItem
import com.metrolist.shared.model.previewThumbnailUrl
import com.metrolist.shared.settings.ExpressiveMiniPlayerButton
import com.metrolist.shared.settings.Settings
import com.metrolist.shared.settings.displayName
import com.metrolist.shared.settings.expressiveMiniPlayerButtons
import com.metrolist.shared.ui.components.PlayerSheetSurface
import com.metrolist.shared.ui.components.WavyCircularProgressIndicator
import com.metrolist.shared.ui.components.currentSongArtworkShape
import com.metrolist.shared.ui.components.images.AsyncImage
import com.metrolist.shared.ui.components.rememberArtworkShapeRotation
import com.metrolist.shared.ui.components.rememberTrackMarquee
import com.metrolist.shared.ui.haptics.HapticEvent
import com.metrolist.shared.ui.haptics.rememberMetrolistHaptics
import com.metrolist.shared.ui.icons.MetrolistIcons
import com.metrolist.shared.ui.theme.rememberReducedMotion
import com.metrolist.shared.ui.tv.tvFocusHighlight
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.stringResource

/** Platform-selected paint tier; no backdrop sampling, extra artwork decode, or animated shader. */
enum class MiniPlayerFinish { STANDARD, GLASS, SOLID_GLASS }

internal class MiniPlayerInk(
    val face: Color,
    val light: Color,
    val shade: Color,
    val text: Color,
    val secondary: Color,
    val action: Color,
    val onAction: Color,
    val sideButton: Color,
    val rim: Color,
)

// Fixed opaque colors keep labels independent of wallpaper and moving content behind the bar.
internal val nightGlass = MiniPlayerInk(
    Color(0xFF202C34), Color(0xFF30464C), Color(0xFF17272F), Color(0xFFF4FBF9),
    Color(0xFFC1D6D4), Color(0xFF9EE4D6), Color(0xFF102E2B), Color(0xFF354D52), Color(0xFF728B8E),
)
internal val dayGlass = MiniPlayerInk(
    Color(0xFFDFEBE8), Color(0xFFF4FBF7), Color(0xFFD8E8E6), Color(0xFF142C2C),
    Color(0xFF40595A), Color(0xFF245E58), Color(0xFFFFFFFF), Color(0xFFC4D9D4), Color(0xFF6D8883),
)

val ExpressiveMiniPlayerHeight = 64.dp
private val ExpressiveMiniPlayerCornerRadius = 32.dp
private val ExpressiveMiniPlayerRingedArtworkSize = 38.dp
private val ExpressiveMiniPlayerProgressRingSize = 54.dp

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun ExpressiveMiniPlayer(
    song: SongItem,
    isPlaying: Boolean,
    isLoading: Boolean,
    active: Boolean,
    onTogglePlay: () -> Unit,
    onSkipNext: () -> Unit,
    onSkipPrevious: () -> Unit,
    onExpand: () -> Unit,
    canSkipNext: Boolean,
    canSkipPrevious: Boolean,
    playbackEnabled: Boolean,
    swipeThresholdPx: Float,
    isVisible: Boolean,
    modifier: Modifier = Modifier,
    swipeEnabled: Boolean = true,
    progress: () -> Float,
    progressAvailable: Boolean,
    isLiked: Boolean,
    isArtistSubscribed: Boolean,
    onLike: (() -> Unit)?,
    onSubscribeToggle: (() -> Unit)?,
    onAddToPlaylist: (() -> Unit)?,
    onDpadExpand: () -> Unit = onExpand,
    playbackActionLabel: String? = null,
    playbackActionIcon: ImageVector? = null,
    finish: MiniPlayerFinish = MiniPlayerFinish.STANDARD,
) {
    val settings = Settings.shared
    val buttons = settings.expressiveMiniPlayerButtons
    val haptics = rememberMetrolistHaptics()
    val scheme = MaterialTheme.colorScheme
    val ink = if (finish == MiniPlayerFinish.STANDARD) null else if (scheme.surface.luminance() < 0.5f) nightGlass else dayGlass
    val containerColor = ink?.face ?: scheme.primaryContainer
    val onContainer = ink?.text ?: scheme.onPrimaryContainer
    val glassWash = remember(finish, ink) {
        if (finish == MiniPlayerFinish.GLASS && ink != null) {
            Brush.horizontalGradient(0f to ink.light, 0.45f to ink.face, 1f to ink.shade)
        } else null
    }
    val glassRim = remember(finish, ink) {
        when {
            ink == null -> null
            finish == MiniPlayerFinish.SOLID_GLASS -> BorderStroke(1.dp, ink.rim)
            else -> BorderStroke(1.dp, Brush.horizontalGradient(listOf(ink.rim, ink.light, ink.rim)))
        }
    }
    val artworkShape = if (settings.expressiveMiniPlayerCookieArtwork) currentSongArtworkShape() else CircleShape
    val layoutDirection = LocalLayoutDirection.current
    val scope = rememberCoroutineScope()
    val artworkMotionScale = scope.coroutineContext[MotionDurationScale]?.scaleFactor ?: 1f
    val reduceMotion = rememberReducedMotion() || artworkMotionScale <= 0f
    val marquee = rememberTrackMarquee(song.id, active && (ink == null || !reduceMotion), 3_000L)
    val artworkMotionEnabled =
        settings.expressiveMiniPlayerCookieArtwork && settings.expressiveMiniPlayerShapeMotion &&
            !reduceMotion
    val artworkShapeRotation by rememberArtworkShapeRotation(
        spinning = active && isPlaying,
        motionEnabled = artworkMotionEnabled,
    )
    var dragOffsetX by remember { mutableFloatStateOf(0f) }
    val playLabel = playbackActionLabel ?: stringResource(if (isPlaying) Res.string.pause else Res.string.play)
    var isFocused by remember { mutableStateOf(false) }

    PlayerSheetSurface(
        modifier =
            modifier
                .fillMaxWidth()
                .onFocusChanged { isFocused = it.isFocused }
                .onPreviewKeyEvent { event ->
                    if (isFocused && event.type == KeyEventType.KeyUp && (event.key == Key.Enter || event.key == Key.DirectionCenter)) {
                        onDpadExpand()
                        true
                    } else {
                        false
                    }
                }.height(ExpressiveMiniPlayerHeight)
                .graphicsLayer {
                    translationX = dragOffsetX
                    alpha = if (isVisible) 1f else 0f
                }.then(
                    if (swipeEnabled) {
                        Modifier.pointerInput(canSkipNext, canSkipPrevious, layoutDirection, swipeThresholdPx) {
                            detectHorizontalDragGestures(
                                onDragStart = { dragOffsetX = 0f },
                                onDragEnd = {
                                    val logical = if (layoutDirection == LayoutDirection.Rtl) -dragOffsetX else dragOffsetX
                                    if (logical < -swipeThresholdPx && canSkipNext) {
                                        onSkipNext()
                                    } else if (logical > swipeThresholdPx && canSkipPrevious) {
                                        onSkipPrevious()
                                    }
                                    val from = dragOffsetX
                                    scope.launch {
                                        Animatable(from).animateTo(
                                            targetValue = 0f,
                                            animationSpec =
                                                spring(
                                                    dampingRatio = Spring.DampingRatioMediumBouncy,
                                                    stiffness = Spring.StiffnessLow,
                                                ),
                                        ) { dragOffsetX = value }
                                    }
                                },
                                onDragCancel = { dragOffsetX = 0f },
                                onHorizontalDrag = { change, amount ->
                                    dragOffsetX += amount
                                    change.consume()
                                },
                            )
                        }
                    } else {
                        Modifier
                    },
                ),
        onClick = onExpand,
        cornerRadius = ExpressiveMiniPlayerCornerRadius,
        expressive = true,
        color = containerColor,
        border = glassRim,
        elevation = if (ink == null) 3.dp else 0.dp,
    ) {
        BoxWithConstraints(
            Modifier.fillMaxWidth()
                .then(if (glassWash == null) Modifier else Modifier.background(glassWash))
                .padding(start = 10.dp, end = 12.dp),
        ) {
            // Keep the default three 48dp targets fully visible even on narrow phones.
            // More actions can still scroll without taking the entire title column.
            val controlsMaxWidth = if (ink == null) maxWidth * 0.5f else maxOf(maxWidth * 0.5f, minOf(144.dp, maxWidth * 0.6f))
            Row(
                modifier = Modifier.fillMaxWidth().height(ExpressiveMiniPlayerHeight),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                val showProgress = settings.showExpressiveMiniPlayerProgress && progressAvailable
                val artworkSize = if (showProgress) ExpressiveMiniPlayerRingedArtworkSize else 44.dp
                Box(
                    contentAlignment = Alignment.Center,
                    modifier = Modifier.size(44.dp),
                ) {
                    Box(
                        contentAlignment = Alignment.Center,
                        modifier =
                            Modifier
                                .size(artworkSize)
                                .graphicsLayer { rotationZ = artworkShapeRotation }
                                .clip(artworkShape)
                                .then(
                                    if (settings.expressiveMiniPlayerArtworkPlayback) {
                                        Modifier
                                            .tvFocusHighlight(artworkShape, scale = 1f)
                                            .clickable(
                                                enabled = playbackEnabled,
                                                role = Role.Button,
                                                onClickLabel = playLabel,
                                                onClick = onTogglePlay,
                                            ).semantics { contentDescription = playLabel }
                                    } else {
                                        Modifier
                                    },
                                ),
                    ) {
                        Box(
                            contentAlignment = Alignment.Center,
                            modifier =
                                Modifier
                                    .fillMaxSize()
                                    .graphicsLayer { rotationZ = -artworkShapeRotation },
                        ) {
                            if (ink != null && song.previewThumbnailUrl.isNullOrBlank()) {
                                // An own-brand sleeve when a local track has no cover; do not start an image request.
                                Box(Modifier.fillMaxSize().background(ink.sideButton), contentAlignment = Alignment.Center) {
                                    Canvas(Modifier.fillMaxSize(0.52f)) {
                                        val stem = Offset(size.width * 0.22f, size.height * 0.5f)
                                        val stroke = size.minDimension * 0.12f
                                        drawLine(ink.action, stem.copy(y = size.height * 0.1f), stem.copy(y = size.height * 0.9f), stroke, StrokeCap.Round)
                                        drawLine(ink.action, stem, Offset(size.width * 0.78f, size.height * 0.1f), stroke, StrokeCap.Round)
                                        drawLine(ink.action, stem, Offset(size.width * 0.78f, size.height * 0.9f), stroke, StrokeCap.Round)
                                    }
                                }
                            } else {
                                AsyncImage(
                                    url = song.previewThumbnailUrl,
                                    contentDescription = null,
                                    modifier = Modifier.fillMaxSize(),
                                    contentScale = ContentScale.Crop,
                                )
                            }
                            // Darkens the artwork only behind the white loading indicator.
                            if (showProgress && isLoading && active) {
                                Box(
                                    Modifier
                                        .fillMaxSize()
                                        .background(Color.Black.copy(alpha = 0.45f)),
                                )
                            }
                            if (isLoading && active) {
                                val loadingText = stringResource(Res.string.loading)
                                LoadingIndicator(
                                    modifier = Modifier.size(24.dp).semantics { contentDescription = loadingText },
                                    color = if (showProgress) Color.White else onContainer,
                                )
                            }
                        }
                    }
                    if (showProgress) {
                        WavyCircularProgressIndicator(
                            progress = progress,
                            modifier = Modifier.requiredSize(ExpressiveMiniPlayerProgressRingSize),
                            color = onContainer,
                            trackColor = onContainer.copy(alpha = 0.25f),
                            animate = active && isPlaying && !isLoading && (ink == null || !reduceMotion),
                        )
                    }
                }
                Spacer(Modifier.width(12.dp))
                Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.Center) {
                    Text(
                        text = song.title,
                        style =
                            MaterialTheme.typography.titleSmall.copy(
                                fontSize = 15.sp,
                                fontWeight = FontWeight.SemiBold,
                                letterSpacing = (-0.2).sp,
                            ),
                        color = onContainer,
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                        modifier = marquee,
                    )
                    Text(
                        text = song.artists.joinToString { it.displayName },
                        style = MaterialTheme.typography.bodySmall.copy(fontSize = 13.sp, letterSpacing = 0.sp),
                        color = ink?.secondary ?: onContainer.copy(alpha = 0.7f),
                        maxLines = 1,
                        softWrap = false,
                        overflow = TextOverflow.Ellipsis,
                        modifier = marquee,
                    )
                }
                if (buttons.isNotEmpty()) {
                    Spacer(Modifier.width(8.dp))
                    Row(
                        modifier = Modifier.widthIn(max = controlsMaxWidth).height(48.dp).horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(if (ink == null) 8.dp else 0.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        buttons.forEach { button ->
                            when (button) {
                                ExpressiveMiniPlayerButton.PREVIOUS -> {
                                    ExpressiveMiniButton(
                                        generousTarget = ink != null,
                                        icon = MetrolistIcons.Rounded.SkipPrevious,
                                        description = stringResource(Res.string.previous),
                                        background = ink?.sideButton ?: scheme.onPrimary,
                                        tint = ink?.text ?: scheme.primary,
                                        enabled = canSkipPrevious,
                                        onClick = onSkipPrevious,
                                    )
                                }

                                ExpressiveMiniPlayerButton.PLAY_PAUSE -> {
                                    ExpressiveMiniButton(
                                        generousTarget = ink != null,
                                        icon =
                                            playbackActionIcon
                                                ?: if (isPlaying) MetrolistIcons.Rounded.Pause else MetrolistIcons.Rounded.PlayArrow,
                                        description = playLabel,
                                        background = ink?.action ?: scheme.primary,
                                        tint = ink?.onAction ?: scheme.onPrimary,
                                        enabled = playbackEnabled,
                                        onClick = onTogglePlay,
                                    )
                                }

                                ExpressiveMiniPlayerButton.NEXT -> {
                                    ExpressiveMiniButton(
                                        generousTarget = ink != null,
                                        icon = MetrolistIcons.Rounded.SkipNext,
                                        description = stringResource(Res.string.next),
                                        background = ink?.sideButton ?: scheme.onPrimary,
                                        tint = ink?.text ?: scheme.primary,
                                        enabled = canSkipNext,
                                        onClick = onSkipNext,
                                    )
                                }

                                ExpressiveMiniPlayerButton.PLAYLIST -> {
                                    ExpressiveMiniButton(
                                        generousTarget = ink != null,
                                        icon = MetrolistIcons.AutoMirrored.Outlined.PlaylistAdd,
                                        description = stringResource(Res.string.add_to_playlist),
                                        background = ink?.sideButton ?: scheme.onPrimary,
                                        tint = ink?.text ?: scheme.primary,
                                        enabled = onAddToPlaylist != null,
                                        onClick = {
                                            haptics.perform(HapticEvent.PRESS)
                                            onAddToPlaylist?.invoke()
                                        },
                                    )
                                }

                                ExpressiveMiniPlayerButton.SUBSCRIBE -> {
                                    ExpressiveMiniButton(
                                        generousTarget = ink != null,
                                        icon =
                                            if (isArtistSubscribed) {
                                                MetrolistIcons.Filled.PersonRemove
                                            } else {
                                                MetrolistIcons.Filled.PersonAdd
                                            },
                                        description =
                                            stringResource(
                                                if (isArtistSubscribed) {
                                                    Res.string.mini_player_unsubscribe_artist
                                                } else {
                                                    Res.string.mini_player_subscribe_artist
                                                },
                                            ),
                                        background = ink?.sideButton ?: scheme.onPrimary,
                                        tint = ink?.text ?: scheme.primary,
                                        enabled = onSubscribeToggle != null,
                                        onClick = {
                                            haptics.toggle(!isArtistSubscribed)
                                            onSubscribeToggle?.invoke()
                                        },
                                    )
                                }

                                ExpressiveMiniPlayerButton.LIKE -> {
                                    ExpressiveMiniButton(
                                        generousTarget = ink != null,
                                        icon = if (isLiked) MetrolistIcons.Filled.Favorite else MetrolistIcons.Outlined.FavoriteBorder,
                                        description =
                                            stringResource(
                                                if (isLiked) Res.string.remove_from_favorites else Res.string.add_to_favorites,
                                            ),
                                        background = ink?.sideButton ?: scheme.onPrimary,
                                        tint = if (ink != null) ink.text else if (isLiked) scheme.error else scheme.primary,
                                        enabled = onLike != null,
                                        onClick = {
                                            haptics.toggle(!isLiked)
                                            onLike?.invoke()
                                        },
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ExpressiveMiniButton(
    generousTarget: Boolean,
    icon: ImageVector,
    description: String,
    background: Color,
    tint: Color,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    Box(
        modifier =
            Modifier
                .size(if (generousTarget) 48.dp else 36.dp)
                .tvFocusHighlight(CircleShape, scale = 1f)
                .clip(CircleShape)
                .clickable(enabled = enabled, role = Role.Button, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            modifier = Modifier.size(36.dp).background(background, CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = icon,
                contentDescription = description,
                tint = if (enabled) tint else tint.copy(alpha = 0.38f),
                modifier = Modifier.size(22.dp),
            )
        }
    }
}
