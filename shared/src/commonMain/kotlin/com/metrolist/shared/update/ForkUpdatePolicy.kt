package com.metrolist.shared.update

/** No fork-owned feed and signing policy have been approved. Never fall back to upstream. */
object ForkUpdatePolicy {
    data class Source(val apiBase: String, val releasePages: String)

    // Deliberately not configurable through preferences, the network, or a stale release cache.
    val source: Source? = null
    val enabled: Boolean get() = source != null
}
