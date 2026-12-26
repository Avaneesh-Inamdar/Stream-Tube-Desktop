package com.streamtube.app

import androidx.test.core.app.ApplicationProvider
import com.streamtube.app.data.LibraryRepository
import com.streamtube.app.data.PersonalFeed
import com.streamtube.app.data.account.AccountRepository
import com.streamtube.app.data.account.MemorySecureStore
import com.streamtube.app.data.db.AppDatabase
import com.streamtube.app.data.db.SearchQuery
import com.streamtube.app.data.innertube.InnerTube
import com.streamtube.app.data.innertube.Items
import com.streamtube.app.data.model.VideoItem
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import kotlin.random.Random

/** Account history import and the personal Home feed built from it. */
@RunWith(RobolectricTestRunner::class)
class AccountSyncTest {
    private val context get() = ApplicationProvider.getApplicationContext<StreamTubeApp>()
    private lateinit var db: AppDatabase
    private lateinit var lib: LibraryRepository

    @Before fun setUp() {
        db = AppDatabase.build(context, inMemory = true)
        val settings = context.container.settings
        val end = System.currentTimeMillis() + 10_000
        while (settings.current.sbUserId.isBlank() && System.currentTimeMillis() < end) {
            org.robolectric.Shadows.shadowOf(android.os.Looper.getMainLooper()).idle(); Thread.sleep(10)
        }
        lib = LibraryRepository(db, settings)
    }

    @After fun tearDown() = db.close()

    private fun v(id: String) = VideoItem(id = id, title = "Video $id", channelName = "Ch", channelUrl = "https://www.youtube.com/channel/UC$id")

    @Test fun importedHistoryKeepsYouTubeOrderAndLocalProgress() = runBlocking {
        lib.recordWatch(v("local1"))
        db.history().setPosition("local1", 5000)
        val added = lib.importHistory(listOf(v("new1"), v("local1"), v("old1"), v("old2")))
        assertEquals(3, added)
        val order = db.history().recent(10).map { it.videoId }
        assertEquals(listOf("local1", "new1", "old1", "old2"), order)
        assertEquals(5000L, db.history().get("local1")!!.positionMs)
        assertEquals(0, lib.importHistory(listOf(v("new1"))))
    }

    @Test fun importedSearchesSkipDuplicatesAndStayBelowLocalOnes() = runBlocking {
        db.misc().addSearch(SearchQuery("lofi beats"))
        val added = lib.importSearches(listOf("Lofi Beats", "rust tutorial", "  ", "cats"))
        assertEquals(2, added)
        assertEquals(listOf("lofi beats", "rust tutorial", "cats"), db.misc().recentSearches(10).map { it.query })
    }

    @Test fun parsesSuggestQueriesAnswers() {
        val answer = """window.google.ac.h(["",[["minecraft",0,[512]],["lofi",0]],{"k":1}])"""
        assertEquals(listOf("minecraft", "lofi"), AccountRepository.parseSuggestions(answer))
        assertEquals(emptyList<String>(), AccountRepository.parseSuggestions("garbage"))
    }

    @Test fun homeFollowsLatestWatchAndSkipsWatchedVideos() = runBlocking {
        lib.recordWatch(v("older"))
        Thread.sleep(5)
        lib.recordWatch(v("latest"))
        val related = mapOf(
            "latest" to listOf(v("r1"), v("older"), v("r2")),
            "older" to listOf(v("o1"), v("r1")),
            "r1" to listOf(v("deep1")),
            "r2" to listOf(v("deep2")),
            "o1" to listOf(v("deep3")),
        )
        val feed = PersonalFeed(
            db, AccountRepository(MemorySecureStore()),
            related = { related[it].orEmpty() }, search = { emptyList() }, random = Random(1),
        )
        val first = feed.first().map { (it as VideoItem).id }
        assertEquals("r1", first.first())
        assertFalse("watched videos are not recommended", "older" in first || "latest" in first)
        assertEquals(first.size, first.toSet().size)
        assertEquals("latest", feed.builtFrom)
        assertTrue(feed.hasMore)
        val next = feed.next().map { (it as VideoItem).id }
        assertTrue(next.isNotEmpty() && next.none { it in first })
    }

    @Test fun itemsCollectParsesWatchedProgressFromWebLockupAndTv() {
        val json = InnerTube.parse(
            """
            {
              "contents": [
                {
                  "videoRenderer": {
                    "videoId": "webHist1",
                    "title": { "simpleText": "Web video" },
                    "lengthText": { "simpleText": "10:00" },
                    "navigationEndpoint": { "watchEndpoint": { "videoId": "webHist1", "startTimeSeconds": "83" } },
                    "thumbnailOverlays": [
                      { "thumbnailOverlayResumePlaybackRenderer": { "percentDurationWatched": 15 } }
                    ]
                  }
                },
                {
                  "lockupViewModel": {
                    "contentId": "lockupHist1",
                    "contentType": "LOCKUP_CONTENT_TYPE_VIDEO",
                    "contentImage": {
                      "thumbnailViewModel": {
                        "overlays": [
                          { "thumbnailBadgeViewModel": { "text": "10:00" } },
                          { "thumbnailOverlayProgressBarViewModel": { "startPercent": 45 } }
                        ]
                      }
                    },
                    "metadata": {
                      "lockupMetadataViewModel": {
                        "title": { "content": "Lockup video" }
                      }
                    }
                  }
                },
                {
                  "tileRenderer": {
                    "contentId": "tvHist1",
                    "metadata": { "tileMetadataRenderer": { "title": { "simpleText": "TV video" } } },
                    "header": {
                      "tileHeaderRenderer": {
                        "thumbnail": {
                          "overlays": [
                            { "thumbnailOverlayTimeStatusRenderer": { "text": { "simpleText": "10:00" } } },
                            { "thumbnailOverlayResumePlaybackRenderer": { "percentDurationWatched": 30 } }
                          ]
                        }
                      }
                    }
                  }
                },
                {
                  "videoRenderer": {
                    "videoId": "noProg1",
                    "title": { "simpleText": "No progress" }
                  }
                }
              ]
            }
            """.trimIndent()
        )
        val byId = Items.collect(json).items.filterIsInstance<VideoItem>().associateBy { it.id }
        assertEquals(83_000L, byId["webHist1"]?.watchedPositionMs)
        assertEquals(270_000L, byId["lockupHist1"]?.watchedPositionMs)
        assertEquals(180_000L, byId["tvHist1"]?.watchedPositionMs)
        assertEquals(0L, byId["noProg1"]?.watchedPositionMs)
    }

    @Test fun importHistoryPersistsSyncedWatchProgress() = runBlocking {
        lib.recordWatch(v("hasLocal").copy(durationSec = 600))
        db.history().setPosition("hasLocal", 45_000L)
        lib.recordWatch(v("zeroLocal"))

        val imported = lib.importHistory(
            listOf(
                v("freshSynced").copy(durationSec = 600, watchedPositionMs = 120_000L),
                v("hasLocal").copy(durationSec = 600, watchedPositionMs = 99_000L),
                v("zeroLocal").copy(durationSec = 600, watchedPositionMs = 180_000L),
            )
        )
        assertEquals(1, imported)
        assertEquals(120_000L, db.history().get("freshSynced")!!.positionMs)
        assertEquals(45_000L, db.history().get("hasLocal")!!.positionMs)
        assertEquals(180_000L, db.history().get("zeroLocal")!!.positionMs)
        assertEquals(600L, db.history().get("zeroLocal")!!.durationSec)
    }
}
