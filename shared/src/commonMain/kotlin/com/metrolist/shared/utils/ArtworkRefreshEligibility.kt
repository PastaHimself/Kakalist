package com.metrolist.shared.utils

/** Provenance can only alter the result of a network refresh of an undersized, resizable cache hit. */
internal suspend inline fun artworkNeedsSourceRefresh(
    width: Int,
    height: Int,
    requested: Int,
    connected: Boolean,
    networkResult: Boolean,
    isResizable: () -> Boolean,
    isVerified: () -> Boolean,
): Boolean =
    connected && !networkResult && width > 0 && height > 0 &&
        maxOf(width, height) < requested.coerceAtMost(MAX_ARTWORK_SIZE_PX) &&
        isResizable() && !isVerified()
