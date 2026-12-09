package com.metrolist.shared.model

/** No cookie, account ID, visitor data or history capability is available through this boundary. */
fun interface AnonymousSongSearch {
    suspend fun firstPage(query: String, publicClientVersion: String, language: String, country: String): String?
}

/** Do not retry authorization or rate-limit denials through another transport. */
class AnonymousSearchRefused(val httpStatus: Int) : Exception("Anonymous search refused: HTTP $httpStatus")

/** A UI cursor is process-local, never a provider query or an authentication capability. */
const val RUST_ANON_CURSOR_PREFIX = "kakalist-anon-v2:"
data class AnonymousQueryScope(val query:String,val filter:SearchFilter,val version:String,val hl:String,val gl:String)
interface AnonymousPagedSearch:AnonymousSongSearch {
    fun clearSession()
    /** Returns null on stale, cross-query, cross-filter, or foreign handles. */
    fun resolve(scope:AnonymousQueryScope,handle:String):String?
    suspend fun page(scope:AnonymousQueryScope,ownProviderCursor:String?):String?
}

/** Fixed public first-page browse only: no cursor, arbitrary params, visitor or account capability. */
fun interface AnonymousPublicBrowse {
    suspend fun page(id: String, publicVersion: String, language: String, country: String): String?
}
