package com.metrolist.shared.playlist

/** No provider identifiers or session material are part of this boundary. */
interface AccountPlaylistPolicy {
    fun moves(order:IntArray, selected:IntArray):List<Pair<Int,Int>>?
    fun acknowledges(http:Int, category:Int):Boolean?
}
