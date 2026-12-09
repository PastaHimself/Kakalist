package com.metrolist.shared.model

/** No cookie, account ID, visitor data or history capability is available through this boundary. */
fun interface AnonymousSongSearch {
    suspend fun firstPage(query: String, publicClientVersion: String, language: String, country: String): String?
}

/** Do not retry authorization or rate-limit denials through another transport. */
class AnonymousSearchRefused(val httpStatus: Int) : Exception("Anonymous search refused: HTTP $httpStatus")
