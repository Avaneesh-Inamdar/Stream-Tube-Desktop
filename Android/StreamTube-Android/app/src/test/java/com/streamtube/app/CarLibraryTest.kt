package com.streamtube.app

import android.os.Looper
import androidx.media3.common.MediaItem
import androidx.media3.session.MediaBrowser
import androidx.media3.session.MediaLibraryService
import androidx.test.core.app.ApplicationProvider
import com.google.common.util.concurrent.ListenableFuture
import com.streamtube.app.data.db.HistoryEntry
import com.streamtube.app.data.db.PlaylistEntity
import com.streamtube.app.data.model.VideoItem
import com.streamtube.app.player.PlaybackService
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.android.controller.ServiceController

/**
 * Android Auto's side of the app: a media browser connects to the playback service the way the
 * car does, browses the library, and plays from it through the app's own player.
 */
@RunWith(RobolectricTestRunner::class)
class CarLibraryTest {
    private val context get() = ApplicationProvider.getApplicationContext<StreamTubeApp>()
    private lateinit var service: ServiceController<PlaybackService>
    private lateinit var browser: MediaBrowser

    @Before fun setUp() {
        val c = context.container
        runBlocking {
            c.db.history().upsert(HistoryEntry("song1", "First song", "Singer", "", "https://i.ytimg.com/vi/song1/hqdefault.jpg", 200, watchedAt = 2))
            c.db.history().upsert(HistoryEntry("song2", "Second song", "Band", "", "https://i.ytimg.com/vi/song2/hqdefault.jpg", 180, watchedAt = 1))
            c.db.history().upsert(HistoryEntry("short1", "A Short", "Someone", "", "", 30, watchedAt = 3, isShort = true))
        }
        service = Robolectric.buildService(PlaybackService::class.java).create()
        val session = PlaybackService::class.java.getDeclaredField("session").apply { isAccessible = true }
            .get(service.get()) as MediaLibraryService.MediaLibrarySession
        browser = MediaBrowser.Builder(context, session.token).buildAsync().await()
    }

    @After fun tearDown() {
        browser.release()
        service.destroy()
    }

    @Test fun rootShowsTheLibrary() {
        val root = browser.getLibraryRoot(null).await().value!!
        val children = browser.getChildren(root.mediaId, 0, 50, null).await().value!!
        assertEquals(listOf("Music", "Recently played", "Playlists", "Downloads"), children.map { it.mediaMetadata.title.toString() })
        assertTrue(children.all { it.mediaMetadata.isBrowsable == true && it.mediaMetadata.isPlayable == false })
    }

    @Test fun historyListsSongsWithArtworkTheCarCanRead() {
        val songs = browser.getChildren("history", 0, 50, null).await().value!!
        assertEquals(listOf("First song", "Second song"), songs.map { it.mediaMetadata.title.toString() })
        assertTrue(songs.all { it.mediaMetadata.isPlayable == true })
        assertEquals("content", songs.first().mediaMetadata.artworkUri?.scheme)
    }

    @Test fun pickingASongPlaysItWithTheRestOfItsListQueued() {
        val songs = browser.getChildren("history", 0, 50, null).await().value!!
        browser.setMediaItem(songs[1])
        browser.prepare()
        browser.play()
        idleUntil { context.container.player.state.value.current?.id == "song2" }
        val state = context.container.player.state.value
        assertEquals(listOf("song1", "song2"), state.queue.map { it.id })
        assertEquals(1, state.queueIndex)
    }

    @Test fun playlistsCanBeBrowsedAndPlayed() {
        val c = context.container
        val id = runBlocking {
            val pid = c.db.playlists().insert(PlaylistEntity(name = "Road trip"))
            c.db.playlists().add(pid, VideoItem("trip1", "Trip song", channelName = "Driver"))
            pid
        }
        val lists = browser.getChildren("playlists", 0, 50, null).await().value!!
        val trip = lists.first { it.mediaMetadata.title.toString() == "Road trip" }
        assertEquals("playlist:$id", trip.mediaId)
        val songs = browser.getChildren(trip.mediaId, 0, 50, null).await().value!!
        assertEquals(listOf("Trip song"), songs.map { it.mediaMetadata.title.toString() })
        browser.setMediaItem(MediaItem.Builder().setMediaId(songs.single().mediaId).build())
        idleUntil { c.player.state.value.current?.id == "trip1" }
    }

    private fun <T> ListenableFuture<T>.await(): T {
        idleUntil { isDone }
        return get()
    }

    private fun idleUntil(done: () -> Boolean) {
        val end = System.currentTimeMillis() + 10_000
        while (!done()) {
            check(System.currentTimeMillis() < end) { "timed out" }
            shadowOf(Looper.getMainLooper()).idle()
            Thread.sleep(10)
        }
    }
}
