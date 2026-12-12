package com.metrolist.android.playback

import com.metrolist.shared.model.SongItem
import com.metrolist.shared.utils.isPrivateWavId

/** Clear Discord and end the normal listening clock, without globally disabling either. */
internal fun SongItem?.forAndroidReporting(): SongItem? =
    this?.takeUnless { it.isLocal && isPrivateWavId(it.id) }

/** The outgoing resource can still be private after current-song metadata changes. */
internal fun isPrivatePlaybackReport(songId: String?, resourceId: String?, eventId: String? = null): Boolean =
    isPrivateWavId(songId) || isPrivateWavId(resourceId) || isPrivateWavId(eventId)
