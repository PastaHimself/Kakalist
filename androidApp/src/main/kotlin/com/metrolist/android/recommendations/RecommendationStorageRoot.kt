package com.metrolist.android.recommendations

import android.content.Context
import java.io.File

/** Evaluate on an opted-in worker only. Not Room, settings, cache, shared storage, external
 * storage or the pending-restore directory. The explicit backup ZIP writer does not enumerate
 * this directory. The recommendation store is single-writer, in the main app process only. */
internal fun recommendationStorageRoot(context: Context): File =
    File(context.applicationContext.noBackupFilesDir, "local-recommendations-v1")
