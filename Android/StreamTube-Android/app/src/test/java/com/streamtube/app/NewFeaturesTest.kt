package com.streamtube.app

import com.streamtube.app.data.CallsToAction
import com.streamtube.app.data.account.AccountRepository
import com.streamtube.app.data.account.MemorySecureStore
import com.streamtube.app.data.account.WatchLaterCover
import com.streamtube.app.data.account.WatchLaterEdit
import com.streamtube.app.data.account.WatchLaterSignInRequired
import com.streamtube.app.data.innertube.InnerTube
import com.streamtube.app.data.innertube.Items
import com.streamtube.app.data.innertube.parseWatchLater
import com.streamtube.app.data.model.PagedResult
import com.streamtube.app.data.model.VideoItem
import com.streamtube.app.player.playbackStartMs
import com.streamtube.app.ui.Pager
import com.streamtube.app.ui.screens.comments.CommentsController
import com.streamtube.app.ui.screens.settings.settingIcon
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Tune
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.flow.toList
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.yield
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import org.schabi.newpipe.extractor.Page

class NewFeaturesTest {
    @Test fun watchLaterRemovalSurvivesAnOlderRefresh() = runTest {
        val pending = CompletableDeferred<Unit>()
        var saved = listOf("first", "second")
        var pagerRefreshing = false
        val pager = Pager(this, first = {
            val snapshot = saved
            if (pagerRefreshing) pending.await()
            PagedResult(snapshot, null)
        }, more = { error("Single page") })
        pager.load()
        yield()
        pagerRefreshing = true
        pager.load(refresh = true)
        yield()
        saved = listOf("first")
        pager.remove("second")
        pending.complete(Unit)
        yield()
        assertEquals(saved, pager.state.value.items)
        assertFalse(pager.state.value.refreshing)
    }

    @Test fun watchLaterRemovalCancelsAnOlderContinuation() = runTest {
        val pending = CompletableDeferred<Unit>()
        val pager = Pager(this, first = { PagedResult(listOf("first"), Page("next")) }, more = {
            pending.await()
            PagedResult(listOf("second"), null)
        })
        pager.load()
        yield()
        pager.loadMore()
        yield()
        pager.remove("second")
        pending.complete(Unit)
        yield()
        assertEquals(listOf("first"), pager.state.value.items)
        assertFalse(pager.state.value.loadingMore)
    }

    @Test fun watchLaterChecksMembershipAndPublishesOnlySuccessfulEdits() = runBlocking {
        val store = watchLaterStore()
        val requests = mutableListOf<Pair<String, JsonObject>>()
        fun expectRequest(endpoint: String, body: String) {
            assertEquals(endpoint to InnerTube.parse(body), requests.last())
        }
        var response = ""
        val repo = AccountRepository(store) { endpoint, client, _, body ->
            assertEquals(InnerTube.Client.WEB, client)
            requests += endpoint to buildJsonObject(body)
            InnerTube.parse(response).jsonObject
        }
        val user = requireNotNull(repo.web.value)
        val edits = mutableListOf<WatchLaterEdit>()
        val observer = launch(start = CoroutineStart.UNDISPATCHED) { repo.watchLaterEdit.toList(edits) }
        response = """{"playlists":[
            {"playlistAddToOptionRenderer":{"playlistId":"other","containsSelectedVideos":"ALL"}},
            {"playlistAddToOptionRenderer":{"playlistId":"WL","containsSelectedVideos":"NONE"}}
        ]}"""
        assertEquals(false, repo.inWatchLater(user, "id"))
        expectRequest("playlist/get_add_to_playlist", """{"videoIds":["id"]}""")

        response = """{"status":"STATUS_SUCCEEDED"}"""
        val cover = WatchLaterCover("first", "private-thumbnail", 5)
        repo.updateWatchLaterCover(user) { cover }
        repo.setWatchLater(user, "id", saved = true)
        val added = requireNotNull(repo.watchLaterCover.value)
        assertEquals(VideoItem.thumbnailFor("id"), added.thumbnail)
        assertEquals(WatchLaterCover("id", added.thumbnail, 6), AccountRepository(store).watchLaterCover.value)
        expectRequest("browse/edit_playlist", """{"playlistId":"WL","actions":[{"action":"ACTION_ADD_VIDEO","addedVideoId":"id"}]}""")
        response = """{"playlists":[{"playlistAddToOptionRenderer":{"playlistId":"WL","containsSelectedVideos":"ALL"}}]}"""
        assertTrue(repo.inWatchLater(user, "id"))

        response = """{"status":"STATUS_FAILED"}"""
        val failure = runCatching { repo.setWatchLater(user, "id", saved = false) }.exceptionOrNull()
        assertTrue(failure is IllegalStateException)
        assertEquals(added, repo.watchLaterCover.value)

        response = """{"status":"STATUS_SUCCEEDED"}"""
        repo.setWatchLater(user, "id", saved = false)
        assertEquals(cover, repo.watchLaterCover.value)
        assertEquals(cover, AccountRepository(store).watchLaterCover.value)
        expectRequest("browse/edit_playlist", """{"playlistId":"WL","actions":[{"action":"ACTION_REMOVE_VIDEO_BY_VIDEO_ID","removedVideoId":"id"}]}""")
        observer.cancelAndJoin()
        assertEquals(listOf(WatchLaterEdit(user, "id", true), WatchLaterEdit(user, "id", false)), edits)
    }

    private fun editableWatchLater(store: MemorySecureStore = watchLaterStore()) =
        AccountRepository(store) { _, _, _, _ -> InnerTube.parse("""{"status":"STATUS_SUCCEEDED"}""").jsonObject }

    @Test fun watchLaterUndoRespectsInterveningRemovals() = runBlocking {
        val store = watchLaterStore()
        val repo = editableWatchLater(store)
        val user = requireNotNull(repo.web.value)
        val cover = WatchLaterCover("first", "private-thumbnail", 5)
        repo.updateWatchLaterCover(user) { cover }

        repo.setWatchLater(user, "id", saved = true)
        repo.setWatchLater(user, "other", saved = false)
        repo.setWatchLater(user, "id", saved = false)
        assertEquals(cover.copy(count = 4), repo.watchLaterCover.value)

        repo.setWatchLater(user, "id", saved = true)
        repo.setWatchLater(user, "first", saved = false)
        assertEquals(WatchLaterCover("id", VideoItem.thumbnailFor("id"), 4), repo.watchLaterCover.value)
        repo.setWatchLater(user, "id", saved = false)
        assertEquals(WatchLaterCover(count = 3), repo.watchLaterCover.value)
        val restored = editableWatchLater(store)
        assertEquals(WatchLaterCover(count = 3), restored.watchLaterCover.value)
        restored.setWatchLater(requireNotNull(restored.web.value), "id", saved = true)
        assertEquals(WatchLaterCover("id", VideoItem.thumbnailFor("id"), 4), AccountRepository(store).watchLaterCover.value)
    }

    @Test fun watchLaterUndoKeepsUnknownCountsUnknown() = runBlocking {
        val repo = editableWatchLater()
        val user = requireNotNull(repo.web.value)

        repo.setWatchLater(user, "first", saved = true)
        repo.setWatchLater(user, "id", saved = true)
        assertEquals(VideoItem.thumbnailFor("id"), repo.watchLaterCover.value?.thumbnail)
        assertEquals(-1L, repo.watchLaterCover.value?.count)
        repo.setWatchLater(user, "id", saved = false)
        assertEquals(WatchLaterCover("first", VideoItem.thumbnailFor("first"), -1), repo.watchLaterCover.value)
        repo.setWatchLater(user, "first", saved = false)
        assertNull(repo.watchLaterCover.value)
    }

    @Test fun watchLaterCoverFollowsTheSessionEvenWhenNamesMatch() = runBlocking {
        val store = MemorySecureStore().apply {
            write("""{
                "web":{"cookies":{},"account":{"name":"Alex"}},
                "tv":{"accessToken":"token","refreshToken":"refresh","expiresAt":9223372036854775807,
                    "account":{"name":"Alex"},"watchLaterCover":{"videoId":"tv","thumbnail":"image","count":2}}
            }""")
        }
        val repo = AccountRepository(store)
        val web = requireNotNull(repo.web.value)
        assertNull(repo.watchLaterCover.value)
        val cover = WatchLaterCover("web", "thumbnail", 7)
        repo.updateWatchLaterCover(web) { cover.copy(previous = WatchLaterCover("old", "image", 6)) }
        repo.updateWatchLaterCover(web) { cover }
        assertEquals(cover, repo.watchLaterCover.value)
        val restored = AccountRepository(store)
        assertEquals(cover, restored.watchLaterCover.value)
        val oldAccount = requireNotNull(restored.web.value)
        restored.disconnectWeb()
        restored.updateWatchLaterCover(oldAccount) { cover }
        assertEquals(WatchLaterCover("tv", "image", 2), restored.watchLaterCover.value)
        val tv = requireNotNull(restored.tv.value)
        restored.updateWatchLaterCover(tv) { null }
        val cleared = AccountRepository(store)
        assertNull(cleared.web.value)
        assertEquals("Alex", cleared.tv.value?.name)
        assertNull(cleared.watchLaterCover.value)
    }

    @Test fun watchLaterRejectsConcurrentEditsToTheSameVideo() = runTest {
        val store = watchLaterStore()
        val pending = CompletableDeferred<Unit>()
        var calls = 0
        val repo = AccountRepository(store) { _, _, _, _ ->
            if (++calls == 1) pending.await()
            InnerTube.parse("""{"status":"STATUS_SUCCEEDED"}""").jsonObject
        }
        val user = requireNotNull(repo.web.value)
        val first = launch(start = CoroutineStart.UNDISPATCHED) { repo.setWatchLater(user, "id", saved = true) }
        val duplicate = runCatching { repo.setWatchLater(user, "id", saved = true) }
        assertTrue(duplicate.exceptionOrNull() is IllegalStateException)
        first.cancelAndJoin()
        repo.setWatchLater(user, "id", saved = true)
        assertEquals(2, calls)
    }

    @Test fun watchLaterRefusesUnknownMembershipAndStaleAccountRequests() {
        val store = watchLaterStore(withTv = true)
        val repo = AccountRepository(store) { endpoint, client, _, _ ->
            assertEquals(InnerTube.Client.WEB, client)
            assertEquals("playlist/get_add_to_playlist", endpoint)
            InnerTube.parse("""{"playlists":[]}""").jsonObject
        }
        val oldAccount = requireNotNull(repo.web.value)
        assertThrows(IllegalStateException::class.java) { runBlocking { repo.inWatchLater(oldAccount, "id") } }
        runBlocking { repo.disconnectWeb() }
        assertNotEquals(oldAccount, requireNotNull(repo.tv.value))
        assertThrows(IllegalStateException::class.java) { runBlocking { repo.watchLater(oldAccount, Page("next")) } }
        assertThrows(IllegalStateException::class.java) { runBlocking { repo.inWatchLater(oldAccount, "id") } }
        assertThrows(IllegalStateException::class.java) { runBlocking { repo.setWatchLater(oldAccount, "id", saved = true) } }
    }

    @Test fun watchLaterRequestsSignInForExpiredSessions() {
        val repo = AccountRepository(watchLaterStore()) { endpoint, _, _, _ ->
            if (endpoint == "browse/edit_playlist") throw InnerTube.ApiException(403, "Forbidden")
            InnerTube.parse("""{"responseContext":{"mainAppWebResponseContext":{"loggedOut":true}},"contents":{"playlistVideoListRenderer":{"contents":[]}}}""").jsonObject
        }
        val account = requireNotNull(repo.web.value)
        assertThrows(WatchLaterSignInRequired::class.java) { runBlocking { repo.watchLater(account) } }
        assertThrows(WatchLaterSignInRequired::class.java) { runBlocking { repo.inWatchLater(account, "id") } }
        assertThrows(WatchLaterSignInRequired::class.java) { runBlocking { repo.setWatchLater(account, "id", saved = true) } }
        assertNull(repo.watchLaterCover.value)
    }

    @Test fun watchLaterCountsOnlyExactVideoTotalsInPlaylistHeaders() {
        fun total(header: String) = parseWatchLater(InnerTube.parse("""
            {"header":$header,"contents":{"playlistVideoListRenderer":{"contents":[
                {"playlistVideoRenderer":{"videoId":"first"}},
                {"nextContinuationData":{"continuation":"next"}}
            ]}}}
        """)).totalCount

        assertEquals(1234L, total("""{"pageHeaderRenderer":{"metadataParts":[
            {"text":{"content":"26,532 views"}},{"text":{"content":"1,234 videos"}}
        ]}}"""))
        assertEquals(37L, total("""{"playlistHeaderRenderer":{"numVideosText":{"runs":[{"text":"37"},{"text":" videos"}]}}}"""))
        assertEquals(1234L, total("""{"playlistHeaderRenderer":{"numVideosText":{"simpleText":"1,234"}}}"""))
        assertNull(total("""{"pageHeaderRenderer":{"metadataParts":[
            {"text":{"content":"123 views"}},{"text":{"content":"1.2K videos"}},{"text":{"content":"2026"}}
        ]}}"""))
    }

    @Test fun watchLaterReadsOnlyThePlaylistAndFollowsWebCommands() {
        val first = parseWatchLater(InnerTube.parse("""
            {"contents":[
                {"playlistVideoListRenderer":{"contents":[
                    {"playlistVideoRenderer":{"videoId":"b","title":{"simpleText":"Second"}}},
                    {"playlistVideoRenderer":{"videoId":"a"}},
                    {"continuationItemRenderer":{"continuationEndpoint":{"continuationCommand":{"token":"next"}}}}
                ]}},
                {"videoRenderer":{"videoId":"recommendation"}},
                {"nextContinuationData":{"continuation":"other"}}
            ]}
        """))
        assertEquals(listOf("b", "a"), first.items.map { it.id })
        assertEquals("Second", first.items.first().title)
        assertEquals("next", first.nextPage?.url)

        val more = parseWatchLater(InnerTube.parse("""
            {"onResponseReceivedCommands":[{"appendContinuationItemsAction":{"continuationItems":[
                {"playlistVideoRenderer":{"videoId":"c"}},
                {"nextContinuationData":{"continuation":"next"}}
            ]}}]}
        """), first.nextPage?.url)
        assertEquals(listOf("c"), more.items.map { it.id })
        assertEquals(-1L, more.totalCount)
        assertNull(more.nextPage)
    }

    @Test fun watchLaterReadsTvTilesAndContinuation() {
        val first = parseWatchLater(InnerTube.parse("""
            {"contents":{"tvBrowseRenderer":{"content":{"entityMetadataRenderer":{"lines":[{"lineRenderer":{"items":[
                {"lineItemRenderer":{"text":"3:47"}},{"lineItemRenderer":{"text":"2 345 видео"}}
            ]}}]},"gridRenderer":{"items":[
                {"tileRenderer":{"contentType":"TILE_CONTENT_TYPE_VIDEO","contentId":"first",
                    "metadata":{"tileMetadataRenderer":{"title":"First video"}}}}
            ],"continuations":[{"nextContinuationData":{"continuation":"more"}}]}}}}}
        """))
        assertEquals(2345L, first.totalCount)
        assertEquals("first", first.items.single().id)
        assertEquals("more", first.nextPage?.url)
        val more = parseWatchLater(InnerTube.parse("""
            {"continuationContents":{"gridContinuation":{"items":[
                {"tileRenderer":{"contentId":"last","metadata":{"tileMetadataRenderer":{"title":"Last video"}}}}
            ]}}}
        """), first.nextPage?.url)
        assertEquals("last", more.items.single().id)
        assertNull(more.nextPage)
    }

    @Test fun watchLaterPrefersMatchingTvPositionOverRoundedProgressAndResumesOnlyAsFallback() {
        val response = InnerTube.parse("""
            {"contents":{"tileRenderer":{
                "contentId":"first","metadata":{"tileMetadataRenderer":{"title":"First video"}},
                "header":{"tileHeaderRenderer":{"thumbnail":{"overlays":[
                    {"thumbnailOverlayTimeStatusRenderer":{"text":{"simpleText":"9:57"}}},
                    {"thumbnailOverlayResumePlaybackRenderer":{"percentDurationWatched":10}}
                ]}}},
                "menu":{"watchEndpoint":{"videoId":"other","startTimeSeconds":99}},
                "onSelectCommand":{"watchEndpoint":{"videoId":"first","startTimeSeconds":47}}
            }}}
        """)
        val video = parseWatchLater(response).items.single()
        assertEquals(47f / 597, video.accountProgress, 0.00001f)
        assertEquals(47_000L, video.playbackStartMs(null, true) { 0L })
        assertEquals(47_169L, video.playbackStartMs(null, true) { 47_169L })
        assertEquals(0L, video.playbackStartMs(null, true) { 597_000L })
        assertEquals(0L, video.playbackStartMs(null, true) { 582_000L })
        assertEquals(0L, video.playbackStartMs(null, true) { 5_000L })
        assertEquals(0L, video.playbackStartMs(null, false) { 47_169L })
        assertEquals(0L, video.copy(durationSec = 0).playbackStartMs(null, true) { 0L })
        assertEquals(2_000L, video.playbackStartMs(2_000L, true) { 47_169L })
        val otherFeed = Items.collect(response).items.single() as VideoItem
        assertEquals(0L, otherFeed.playbackStartMs(null, true) { 0L })
    }

    @Test fun watchLaterReadsWebProgressOnContinuationAndReplaysFinishedVideos() {
        val videos = parseWatchLater(InnerTube.parse("""
            {"onResponseReceivedActions":[{"appendContinuationItemsAction":{"continuationItems":[
                {"playlistVideoRenderer":{"videoId":"exact","lengthText":{"simpleText":"10:00"},
                    "navigationEndpoint":{"watchEndpoint":{"videoId":"exact","startTimeSeconds":"83"}}}},
                {"playlistVideoRenderer":{"videoId":"approx","lengthText":{"simpleText":"10:00"},
                    "navigationEndpoint":{"watchEndpoint":{"videoId":"approx","startTimeSeconds":601}},
                    "thumbnailOverlays":[{"thumbnailOverlayResumePlaybackRenderer":{"percentDurationWatched":30}}]}},
                {"lockupViewModel":{"contentId":"done","contentType":"LOCKUP_CONTENT_TYPE_VIDEO",
                    "metadata":{"lockupMetadataViewModel":{}},
                    "contentImage":{"thumbnailViewModel":{"overlays":[
                        {"thumbnailBadgeViewModel":{"text":"10:00"}},
                        {"thumbnailOverlayProgressBarViewModel":{"startPercent":100}}
                    ]}}}},
                {"playlistVideoRenderer":{"videoId":"invalid","lengthText":{"simpleText":"10:00"},
                    "navigationEndpoint":{"watchEndpoint":{"videoId":"invalid","startTimeSeconds":"NaN"}},
                    "thumbnailOverlays":[{"thumbnailOverlayResumePlaybackRenderer":{"percentDurationWatched":101}}]}},
                {"playlistVideoRenderer":{"videoId":"unknownLength",
                    "navigationEndpoint":{"watchEndpoint":{"videoId":"unknownLength","startTimeSeconds":42}}}}
            ]}}]}
        """), "more").items
        assertEquals(listOf(83_000L, 180_000L, 0L, 0L, 0L), videos.map { it.playbackStartMs(null, true) { 0L } })
        assertEquals(1f, videos[2].accountProgress, 0f)
        assertEquals(0f, videos[3].accountProgress, 0f)
        assertEquals(42_000L, videos[4].copy(durationSec = 600).playbackStartMs(null, true) { 0L })
    }

    @Test fun watchLaterDistinguishesEmptyFromRejectedOrUnexpectedResponses() {
        val empty = """{"contents":{"playlistVideoListRenderer":{"contents":[]}}}"""
        assertTrue(parseWatchLater(InnerTube.parse(empty)).items.isEmpty())
        for (response in listOf(
            """{"alerts":[{"alertRenderer":{"type":"ERROR"}}],"contents":{"playlistVideoListRenderer":{"contents":[]}}}""",
            """{"contents":{}}""",
        )) {
            assertThrows(IllegalStateException::class.java) { parseWatchLater(InnerTube.parse(response)) }
        }
    }

    private val vtt = """
        WEBVTT
        Kind: captions

        00:00:01.000 --> 00:00:03.500
        welcome back to the channel

        00:00:03.500 --> 00:00:06.000
        if you like this video

        00:00:06.000 --> 00:00:08.200
        make sure to subscribe and hit the bell

        00:01:10.000 --> 00:01:12.000
        I like how this turned out

        01:00:00.000 --> 01:00:02.000
        don't forget to <c>smash</c> that like button
    """.trimIndent()

    @Test fun callsToActionFromCaptions() {
        val found = CallsToAction.find(vtt)
        assertEquals(2, found.size)
        val first = found[0]
        assertTrue(first.subscribe)
        assertTrue(first.like)
        assertEquals(3_500L, first.startMs)
        assertEquals(8_200L, first.endMs)
        // "I like how this turned out" is not a call to action.
        assertTrue(found.none { it.startMs == 70_000L })
        val last = found[1]
        assertEquals(3_600_000L, last.startMs)
        assertTrue(last.like && !last.subscribe)
    }

    @Test fun commentTimestamps() {
        assertEquals(83L, CommentsController.timestampOf("the drop at 1:23 is insane"))
        assertEquals(3723L, CommentsController.timestampOf("1:02:03 best part"))
        assertNull(CommentsController.timestampOf("no time here, 12345"))
        assertNull(CommentsController.timestampOf("ratio 10:3"))
    }

    @Test fun commentLikeCounts() {
        assertEquals("13", CommentsController.bump("12", 1))
        assertEquals("1", CommentsController.bump("", 1))
        assertEquals("", CommentsController.bump("1", -1))
        assertEquals("1.2K", CommentsController.bump("1.2K", 1))
    }

    @Test fun everySettingHasAnIcon() {
        val titles = listOf(
            "Theme", "Pure black dark theme", "Material You colors", "Rounded thumbnails", "Start page", "Grid columns", "Navigation bar labels",
            "YouTube language", "Region", "Home feed", "Hide Explore chips", "Hide Shorts", "Hide live streams", "Hide upcoming / premieres",
            "Hide watched videos", "Hide channel avatars", "Hide view counts", "Hide subscriber counts", "Hide comments", "Hide related videos",
            "Hide description", "Hide chapters", "Default quality on Wi-Fi", "Preferred codec", "Default speed", "Autoplay next video",
            "Background play", "Picture-in-picture", "Resume where you left off", "Loop videos by default", "Audio only by default",
            "Force original audio", "Rotate to fullscreen", "Seek bar preview thumbnails", "Show video title in player", "Hide controls after",
            "Double-tap to seek", "Hold for speed", "Swipe for brightness", "Swipe for volume", "Swipe down to exit fullscreen",
            "Captions on by default", "Caption size", "Caption background", "Enable SponsorBlock", "Show skip notifications",
            "Minimum segment duration", "Private user ID", "API server", "Show dislikes", "Show as percentage", "Dislikes on Shorts",
            "DeArrow titles", "DeArrow thumbnails", "Thumbnail server", "Download on Wi-Fi only", "Open downloads", "Save watch history",
            "Clear watch history", "Save search history", "Clear search history", "Import subscriptions", "Export full backup",
            "Restore full backup", "Proxy type", "Host", "Port", "Use IPv4 only", "Reset all settings",
        )
        val generic = titles.filter { settingIcon(it) == Icons.Outlined.Tune }
        assertTrue("Settings without their own icon: $generic", generic.isEmpty())
        assertNotEquals(settingIcon("Swipe for volume"), settingIcon("Swipe for brightness"))
    }
}
