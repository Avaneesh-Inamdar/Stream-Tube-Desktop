package com.streamtube.app

import androidx.test.core.app.ApplicationProvider
import com.streamtube.app.data.FeedRepository
import com.streamtube.app.data.LibraryRepository
import com.streamtube.app.data.PersonalFeed
import com.streamtube.app.data.YouTubeRepository
import com.streamtube.app.data.account.AccountRepository
import com.streamtube.app.data.account.MemorySecureStore
import com.streamtube.app.data.db.AppDatabase
import com.streamtube.app.data.db.FeedVideo
import com.streamtube.app.data.db.SearchQuery
import com.streamtube.app.data.db.Subscription
import com.streamtube.app.data.innertube.InnerTube
import com.streamtube.app.data.innertube.Items
import com.streamtube.app.data.model.ChannelItem
import com.streamtube.app.data.model.VideoItem
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.schabi.newpipe.extractor.NewPipe
import org.schabi.newpipe.extractor.downloader.Downloader
import org.schabi.newpipe.extractor.downloader.Request as NpRequest
import org.schabi.newpipe.extractor.downloader.Response as NpResponse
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

    @Test fun itemsCollectExtractsDurationFromLockupVideoRendererAndSkipsMembersOnly() {
        val json = InnerTube.parse(
            """
            {
              "contents": [
                {
                  "lockupViewModel": {
                    "contentId": "lkStr",
                    "contentType": "LOCKUP_CONTENT_TYPE_VIDEO",
                    "contentImage": {
                      "thumbnailViewModel": {
                        "overlays": [
                          { "thumbnailBadgeViewModel": { "text": "4:56" } }
                        ]
                      }
                    },
                    "metadata": {
                      "lockupMetadataViewModel": {
                        "title": { "content": "String badge" }
                      }
                    }
                  }
                },
                {
                  "lockupViewModel": {
                    "contentId": "lkObj",
                    "contentType": "LOCKUP_CONTENT_TYPE_VIDEO",
                    "contentImage": {
                      "thumbnailViewModel": {
                        "overlays": [
                          { "thumbnailBadgeViewModel": { "text": { "content": "\u200E١٢:٣٤\u200F" } } }
                        ]
                      }
                    },
                    "metadata": {
                      "lockupMetadataViewModel": {
                        "title": { "content": "Arabic content badge" },
                        "metadata": {
                          "contentMetadataViewModel": {
                            "metadataRows": [
                              {
                                "metadataParts": [
                                  { "text": { "content": "٥١٤ ألف مشاهدة" } },
                                  { "text": { "content": "2 days ago" } }
                                ]
                              }
                            ]
                          }
                        }
                      }
                    }
                  }
                },
                {
                  "lockupViewModel": {
                    "contentId": "lkLive",
                    "contentType": "LOCKUP_CONTENT_TYPE_VIDEO",
                    "contentImage": {
                      "thumbnailViewModel": {
                        "overlays": [
                          {
                            "thumbnailBadgeViewModel": {
                              "text": "مباشر",
                              "badgeStyle": "THUMBNAIL_OVERLAY_BADGE_STYLE_LIVE"
                            }
                          }
                        ]
                      }
                    },
                    "metadata": {
                      "lockupMetadataViewModel": {
                        "title": { "content": "Arabic live" }
                      }
                    }
                  }
                },
                {
                  "lockupViewModel": {
                    "contentId": "lkMember",
                    "contentType": "LOCKUP_CONTENT_TYPE_VIDEO",
                    "contentImage": {
                      "thumbnailViewModel": {
                        "overlays": [
                          { "thumbnailBadgeViewModel": { "text": "29:44" } }
                        ]
                      }
                    },
                    "metadata": {
                      "lockupMetadataViewModel": {
                        "title": { "content": "Members only" },
                        "metadata": {
                          "contentMetadataViewModel": {
                            "metadataRows": [
                              {
                                "badges": [
                                  { "badgeViewModel": { "badgeText": "Members only", "badgeStyle": "BADGE_MEMBERS_ONLY" } }
                                ]
                              }
                            ]
                          }
                        }
                      }
                    }
                  }
                },
                {
                  "videoRenderer": {
                    "videoId": "vrBadge",
                    "title": { "simpleText": "Badge fallback" },
                    "contentImage": {
                      "thumbnailViewModel": {
                        "overlays": [
                          { "thumbnailBadgeViewModel": { "text": "7:05" } }
                        ]
                      }
                    }
                  }
                },
                {
                  "videoRenderer": {
                    "videoId": "vrSecs",
                    "title": { "simpleText": "Seconds fallback" },
                    "lengthSeconds": "185"
                  }
                }
              ]
            }
            """.trimIndent()
        )
        val filtered = Items.collect(json, skipMembersOnly = true).items.filterIsInstance<VideoItem>().associateBy { it.id }
        assertEquals(296L, filtered["lkStr"]?.durationSec)
        assertEquals(754L, filtered["lkObj"]?.durationSec)
        assertEquals("", filtered["lkObj"]?.channelName)
        assertTrue(filtered["lkLive"]?.isLive == true)
        assertEquals(0L, filtered["lkLive"]?.durationSec)
        assertNull(filtered["lkMember"])
        assertEquals(425L, filtered["vrBadge"]?.durationSec)
        assertEquals(185L, filtered["vrSecs"]?.durationSec)

        val unfiltered = Items.collect(json, skipMembersOnly = false).items.filterIsInstance<VideoItem>().associateBy { it.id }
        assertEquals(1784L, unfiltered["lkMember"]?.durationSec)
    }

    @Test fun feedRepositoryMapAccountFeedMatchesChannelsAndPreservesOrderAndDurations() {
        val subA = Subscription("https://www.youtube.com/channel/UCaaaaaaaaaaaaaaaaaaaaaa", "UCaaaaaaaaaaaaaaaaaaaaaa", "Alpha Channel", null)
        val subB = Subscription("https://www.youtube.com/channel/UCbbbbbbbbbbbbbbbbbbbbbb", "UCbbbbbbbbbbbbbbbbbbbbbb", "Beta Channel", null)
        val subC = Subscription("https://www.youtube.com/channel/UCcccccccccccccccccccccc", "UCcccccccccccccccccccccc", "Gamma Channel", null)
        val now = 1_800_000_000_000L
        val existing = mapOf(
            "vByUrl" to FeedVideo("vByUrl", subA.channelUrl, subA.name, "Old", "", 333L, 10L, now - 10_000L, false)
        )
        val remote = listOf(
            VideoItem("vByUrl", "URL match", channelName = "Other", channelUrl = subA.channelUrl, durationSec = 0L, uploadedAt = now - 3_600_000L),
            VideoItem("vById", "ID match", channelName = "Other", channelUrl = "https://www.youtube.com/channel/UCbbbbbbbbbbbbbbbbbbbbbb?sub=1", durationSec = 240L, uploadedAt = now - 3_600_000L),
            VideoItem("vByName", "Name match", channelName = " gamma channel ", channelUrl = "", durationSec = 180L, uploadedAt = now - 1_800_000L),
            VideoItem("vUnsub", "Ignored", channelName = "Stranger", channelUrl = "https://www.youtube.com/channel/UCdddddddddddddddddddddd", durationSec = 100L, uploadedAt = now),
        )

        val mapped = FeedRepository.mapAccountFeed(remote, listOf(subA, subB, subC), existing, now)
        assertEquals(listOf("vByUrl", "vById", "vByName"), mapped.map { it.videoId })
        val byId = mapped.associateBy { it.videoId }
        assertEquals(333L, byId["vByUrl"]!!.durationSec)
        assertEquals(subB.channelUrl, byId["vById"]!!.channelUrl)
        assertEquals(240L, byId["vById"]!!.durationSec)
        assertEquals(subC.channelUrl, byId["vByName"]!!.channelUrl)
        assertEquals(180L, byId["vByName"]!!.durationSec)
        assertTrue(byId["vByUrl"]!!.uploadedAt > byId["vById"]!!.uploadedAt)
        assertTrue(byId["vByName"]!!.uploadedAt > byId["vByUrl"]!!.uploadedAt)
    }

    @Test fun feedRepositoryRefreshUsesChannelVideosAndPreservesDurationOnRssFallback() = runBlocking {
        val chWeb = ChannelItem("https://www.youtube.com/channel/UCaaaaaaaaaaaaaaaaaaaaaa", "UCaaaaaaaaaaaaaaaaaaaaaa", "Web Ch", null)
        val chRss = ChannelItem("https://www.youtube.com/channel/UCbbbbbbbbbbbbbbbbbbbbbb", "UCbbbbbbbbbbbbbbbbbbbbbb", "RSS Ch", null)
        lib.subscribe(chWeb)
        lib.subscribe(chRss)
        db.feed().upsert(
            listOf(FeedVideo("rssVid12345", chRss.url, chRss.name, "Old RSS", "", 615L, 5L, System.currentTimeMillis() - 5_000L, false))
        )
        val rssXml = """
            <?xml version="1.0" encoding="UTF-8"?>
            <feed xmlns:yt="http://www.youtube.com/xml/schemas/2015" xmlns:media="http://search.yahoo.com/mrss/" xmlns="http://www.w3.org/2005/Atom">
              <id>yt:channel:${chRss.id}</id>
              <yt:channelId>${chRss.id}</yt:channelId>
              <title>RSS Ch</title>
              <author><name>RSS Ch</name><uri>${chRss.url}</uri></author>
              <entry>
                <id>yt:video:rssVid12345</id>
                <yt:videoId>rssVid12345</yt:videoId>
                <yt:channelId>${chRss.id}</yt:channelId>
                <title>Updated RSS Title</title>
                <link rel="alternate" href="https://www.youtube.com/watch?v=rssVid12345"/>
                <author><name>RSS Ch</name><uri>${chRss.url}</uri></author>
                <published>2026-12-24T12:00:00+00:00</published>
                <updated>2026-12-24T12:00:00+00:00</updated>
                <media:group>
                  <media:title>Updated RSS Title</media:title>
                  <media:thumbnail url="https://i.ytimg.com/vi/rssVid12345/hqdefault.jpg" width="480" height="360"/>
                  <media:community><media:statistics views="42"/></media:community>
                </media:group>
              </entry>
            </feed>
        """.trimIndent()
        val previous = NewPipe.getDownloader()
        NewPipe.init(object : Downloader() {
            override fun execute(request: NpRequest): NpResponse =
                NpResponse(200, "OK", emptyMap(), rssXml, request.url())
        })
        try {
            val repo = FeedRepository(
                db = db,
                yt = YouTubeRepository(),
                channelVideos = { id ->
                    if (id == chWeb.id) {
                        listOf(
                            VideoItem(
                                id = "webVid12345", title = "Web Upload", channelName = chWeb.name,
                                channelUrl = chWeb.url, durationSec = 512L, viewCount = 99L,
                                uploadedAt = System.currentTimeMillis() - 1_000L,
                            )
                        )
                    } else emptyList()
                },
            )
            assertEquals(0, repo.refresh())
            val stored = db.feed().latest(10).associateBy { it.videoId }
            assertEquals(512L, stored["webVid12345"]?.durationSec)
            assertEquals("Updated RSS Title", stored["rssVid12345"]?.title)
            assertEquals(615L, stored["rssVid12345"]?.durationSec)
        } finally {
            NewPipe.init(previous)
        }
    }

    @Test fun personalFeedPrefersNonZeroDurationWhenMergingDuplicates() = runBlocking {
        lib.recordWatch(v("seed"))
        db.misc().addSearch(SearchQuery("kotlin"))
        val feed = PersonalFeed(
            db, AccountRepository(MemorySecureStore()),
            related = { listOf(v("dup1").copy(durationSec = 0L), v("only0").copy(durationSec = 0L)) },
            search = { listOf(v("dup1").copy(durationSec = 420L)) },
            random = Random(1),
        )
        val byId = feed.first().filterIsInstance<VideoItem>().associateBy { it.id }
        assertEquals(420L, byId["dup1"]?.durationSec)
        assertEquals(0L, byId["only0"]?.durationSec)
    }

    @Test fun itemsCollectKeepsFirstContinuationItemViewModelAndParsesPlaylistLockups() {
        val json = InnerTube.parse(
            """
            {
              "contents": [
                {
                  "lockupViewModel": {
                    "contentId": "plVid123456",
                    "contentType": "LOCKUP_CONTENT_TYPE_VIDEO",
                    "contentImage": {
                      "thumbnailViewModel": {
                        "overlays": [
                          { "thumbnailBottomOverlayViewModel": { "badges": [ { "thumbnailBadgeViewModel": { "text": "3:55" } } ] } }
                        ]
                      }
                    },
                    "metadata": {
                      "lockupMetadataViewModel": {
                        "title": { "content": "Playlist video" }
                      }
                    }
                  }
                },
                {
                  "continuationItemViewModel": {
                    "continuationCommand": {
                      "innertubeCommand": {
                        "continuationCommand": { "token": "firstMainToken" }
                      }
                    }
                  }
                },
                {
                  "continuationItemViewModel": {
                    "continuationCommand": {
                      "innertubeCommand": {
                        "continuationCommand": { "token": "secondFooterToken" }
                      }
                    }
                  }
                }
              ]
            }
            """.trimIndent()
        )
        val page = Items.collect(json)
        val v = page.items.filterIsInstance<VideoItem>().single()
        assertEquals("plVid123456", v.id)
        assertEquals(235L, v.durationSec)
        assertEquals("firstMainToken", page.continuation)
    }

    @Test fun feedRepositorySkipsZeroDurationAccountFeedAndBackfillsHistoryDuration() = runBlocking {
        val ch = ChannelItem("https://www.youtube.com/channel/UCaaaaaaaaaaaaaaaaaaaaaa", "UCaaaaaaaaaaaaaaaaaaaaaa", "Ch A", null)
        lib.subscribe(ch)
        db.feed().upsert(
            listOf(FeedVideo("histDur1234", ch.url, ch.name, "From Feed", "", 0L, 10L, System.currentTimeMillis() - 1_000L, false))
        )
        lib.recordWatch(v("histDur1234").copy(durationSec = 777L))

        val calls = java.util.concurrent.atomic.AtomicInteger(0)
        val repo = FeedRepository(
            db = db,
            yt = YouTubeRepository(),
            channelVideos = { _ ->
                calls.incrementAndGet()
                kotlinx.coroutines.delay(50)
                listOf(
                    VideoItem(
                        id = "webDur12345", title = "With Duration", channelName = ch.name,
                        channelUrl = ch.url, durationSec = 512L, viewCount = 99L,
                        uploadedAt = System.currentTimeMillis(),
                    )
                )
            },
        )
        val backfilled = repo.feed.first().first { it.id == "histDur1234" }
        assertEquals(777L, backfilled.durationSec)

        val (r1, r2) = kotlinx.coroutines.coroutineScope {
            val a = async { repo.refresh() }
            val b = async { repo.refresh() }
            a.await() to b.await()
        }
        assertEquals(0, r1)
        assertEquals(0, r2)
        assertEquals(1, calls.get())
        assertEquals(512L, db.feed().latest(10).first { it.videoId == "webDur12345" }.durationSec)
    }
}
