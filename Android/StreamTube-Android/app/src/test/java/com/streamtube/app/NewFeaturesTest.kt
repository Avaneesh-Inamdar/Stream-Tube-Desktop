package com.streamtube.app

import com.streamtube.app.data.CallsToAction
import com.streamtube.app.data.innertube.InnerTube
import com.streamtube.app.data.innertube.parseWatchLater
import com.streamtube.app.ui.screens.comments.CommentsController
import com.streamtube.app.ui.screens.settings.settingIcon
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Tune
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class NewFeaturesTest {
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
        assertNull(more.nextPage)
    }

    @Test fun watchLaterReadsTvTilesAndContinuation() {
        val first = parseWatchLater(InnerTube.parse("""
            {"contents":{"gridRenderer":{"items":[
                {"tileRenderer":{"contentType":"TILE_CONTENT_TYPE_VIDEO","contentId":"first",
                    "metadata":{"tileMetadataRenderer":{"title":"First video"}}}}
            ],"continuations":[{"nextContinuationData":{"continuation":"more"}}]}}}
        """))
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

    @Test fun watchLaterDistinguishesEmptyFromRejectedOrUnexpectedResponses() {
        val empty = """{"contents":{"playlistVideoListRenderer":{"contents":[]}}}"""
        assertTrue(parseWatchLater(InnerTube.parse(empty)).items.isEmpty())
        for (response in listOf(
            """{"responseContext":{"mainAppWebResponseContext":{"loggedOut":true}},"contents":{"playlistVideoListRenderer":{"contents":[]}}}""",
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
