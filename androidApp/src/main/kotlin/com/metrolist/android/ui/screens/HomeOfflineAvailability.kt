package com.metrolist.android.ui.screens

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.map

/** Online Home accepts all rows; it must not start a Room query just to discard its result. */
internal fun homeOfflineIds(
    offline: Boolean,
    query: () -> Flow<List<String>>,
): Flow<Set<String>> =
    if (!offline) flowOf(emptySet()) else query().map { it.toSet() }.distinctUntilChanged().flowOn(Dispatchers.Default)
