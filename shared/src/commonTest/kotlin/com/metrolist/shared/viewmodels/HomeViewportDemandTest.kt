package com.metrolist.shared.viewmodels

import com.metrolist.innertubex.InnerTube
import com.metrolist.shared.api.YouTubeRepository
import com.metrolist.shared.model.SongItem
import com.metrolist.shared.settings.Settings
import com.metrolist.shared.viewmodels.HomeViewModel.HomeUiState
import com.russhwolf.settings.MapSettings
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.client.plugins.contentnegotiation.ContentNegotiation
import io.ktor.http.HttpHeaders
import io.ktor.http.content.TextContent
import io.ktor.http.headersOf
import io.ktor.serialization.kotlinx.json.json
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class HomeViewportDemandTest {
    @Test
    fun fullHomeWaitsForViewportWithoutDroppingProviderPages() = runBlocking {
        Settings.replaceSharedForTest(Settings(MapSettings()))
        val tokens = mutableListOf<String>()
        val client = HttpClient(MockEngine { request ->
            val t = Json.parseToJsonElement((request.body as TextContent).text).jsonObject["continuation"]!!.jsonPrimitive.content
            tokens += t
            fun item(id: String) = """{"musicResponsiveListItemRenderer":{"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"$id"}]}}}],"playlistItemData":{"videoId":"$id"}}}"""
            fun next(token: String) = """"continuations":[{"nextContinuationData":{"continuation":"$token"}}]"""
            val payload = when (t) {
                "vertical" -> """{"sectionListContinuation":{"contents":[{"musicShelfRenderer":{"title":{"runs":[{"text":"Fixture"}]},"contents":[${item("a")}],${next("shelf-1")}}}],${next("next-vertical")}}}"""
                "shelf-1" -> """{"musicShelfContinuation":{"contents":[${item("b")}],${next("shelf-2")}}}"""
                "shelf-2" -> """{"musicShelfContinuation":{"contents":[${item("c")}]}}"""
                "next-vertical" -> """{"sectionListContinuation":{"contents":[{"musicShelfRenderer":{"contents":[${item("d")}]}}]}}"""
                else -> error("unexpected request")
            }
            respond("""{"continuationContents":$payload}""", headers = headersOf(HttpHeaders.ContentType, "application/json"))
        }) { install(ContentNegotiation) { json(Json { ignoreUnknownKeys = true }) } }
        try {
            val repo = YouTubeRepository(InnerTube(client, retryDelay = {}))
            val rendered = SongItem("visible", "First song", null, emptyList(), null)
            val state = HomeUiState(quickPicks = listOf(rendered), continuation = "vertical")
            suspend fun read() = repo.getHomeSectionsContinuation(state.continuation!!)
            assertTrue(state.shouldPreloadHomeContinuation(viewportDriven = false))
            val eager = read()
            assertEquals(listOf("vertical","shelf-1","shelf-2"), tokens)
            tokens.clear()
            assertFalse(state.shouldPreloadHomeContinuation(viewportDriven = true))
            val trigger = HomePaginationTrigger()
            assertFalse(trigger.shouldLoad(state, false, 0))
            assertEquals("visible", state.quickPicks.single().id)
            assertTrue(tokens.isEmpty())
            // A short viewport may already be near its end with zero scroll.
            assertTrue(trigger.shouldLoad(state, true, 0))
            assertEquals(eager, read())
            assertEquals(listOf("vertical","shelf-1","shelf-2"), tokens)
            assertEquals(listOf("a","b","c"), eager.first.single().items.map { it.id })
            assertEquals("next-vertical", eager.second)
            assertFalse(trigger.shouldLoad(state, true, 0))
            val second = state.copy(continuation = eager.second, requestedHomeContinuations = setOf("vertical"))
            // A second short page is not automatically chased indefinitely.
            assertFalse(trigger.shouldLoad(second, true, 0))
            assertFalse(state.hasManualHomeContinuation())
            assertTrue(second.hasManualHomeContinuation())
            assertFalse(second.copy(isLoadingMore = true).hasManualHomeContinuation())
            assertFalse(second.copy(loadMoreError = true).hasManualHomeContinuation())
            // The accessibility button calls the same page loader; no scroll event or synthetic gesture.
            val (finalShelves, end) = repo.getHomeSectionsContinuation(second.continuation!!)
            assertEquals(listOf("d"), finalShelves.single().items.map { it.id })
            assertEquals(listOf("vertical", "shelf-1", "shelf-2", "next-vertical"), tokens)
            assertFalse(second.copy(continuation = end).hasManualHomeContinuation())
            assertTrue(state.copy(quickPicks = emptyList()).shouldPreloadHomeContinuation(true))
            assertFalse(state.copy(continuation = null).shouldPreloadHomeContinuation(true))
        } finally {
            client.close()
            Settings.replaceSharedForTest(null)
        }
    }
}
