package com.streamtube.app.player

import android.content.Context
import android.net.Uri
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.session.LibraryResult
import androidx.media3.session.MediaLibraryService.LibraryParams
import androidx.media3.session.MediaLibraryService.MediaLibrarySession
import androidx.media3.session.MediaSession
import com.google.common.collect.ImmutableList
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import com.google.common.util.concurrent.SettableFuture
import com.streamtube.app.AppContainer
import com.streamtube.app.data.Kiosk
import com.streamtube.app.data.SearchFilter
import com.streamtube.app.data.db.DownloadEntity
import com.streamtube.app.data.model.VideoItem
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import java.util.concurrent.ConcurrentHashMap

/**
 * What Android Auto (and other media browsers) can browse and play: YouTube's music picks, what
 * was played lately, the user's playlists and downloads, and search, also by voice ("play … on
 * Stream Tube"). Picking a song plays it with the rest of its list queued after it.
 */
internal class CarLibrary(private val context: Context, private val c: AppContainer) : MediaLibrarySession.Callback {
    /** The songs each list showed last, to queue the rest of the list after the one picked. */
    private val lists = ConcurrentHashMap<String, List<VideoItem>>()
    private val titles = ConcurrentHashMap<String, String>()

    override fun onConnect(session: MediaSession, controller: MediaSession.ControllerInfo): MediaSession.ConnectionResult {
        if (controller.packageName in CAR_PACKAGES) c.player.carConnected = true
        return super.onConnect(session, controller)
    }

    override fun onDisconnected(session: MediaSession, controller: MediaSession.ControllerInfo) {
        if (controller.packageName in CAR_PACKAGES) c.player.carConnected = false
    }

    override fun onGetLibraryRoot(
        session: MediaLibrarySession, browser: MediaSession.ControllerInfo, params: LibraryParams?,
    ): ListenableFuture<LibraryResult<MediaItem>> =
        Futures.immediateFuture(LibraryResult.ofItem(folder(ROOT, "Stream Tube"), params))

    override fun onGetItem(
        session: MediaLibrarySession, browser: MediaSession.ControllerInfo, mediaId: String,
    ): ListenableFuture<LibraryResult<MediaItem>> {
        val (parent, id) = split(mediaId)
        val v = lists[parent]?.firstOrNull { it.id == id }
        return Futures.immediateFuture(
            if (v != null) LibraryResult.ofItem(song(parent, v), null) else LibraryResult.ofError(LibraryResult.RESULT_ERROR_BAD_VALUE)
        )
    }

    override fun onGetChildren(
        session: MediaLibrarySession, browser: MediaSession.ControllerInfo, parentId: String,
        page: Int, pageSize: Int, params: LibraryParams?,
    ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> = async {
        val items: List<MediaItem> = when {
            parentId == ROOT -> listOf(
                folder(MUSIC, "Music"), folder(HISTORY, "Recently played"),
                folder(PLAYLISTS, "Playlists"), folder(DOWNLOADS, "Downloads"),
            )
            parentId == MUSIC -> songs(MUSIC, "Music", c.youtube.kiosk(Kiosk.Music).items.filterIsInstance<VideoItem>())
            parentId == HISTORY -> songs(HISTORY, "Recently played", c.db.history().recent(100).filter { !it.isShort }.map { it.toVideo() })
            parentId == PLAYLISTS -> c.db.playlists().allPlaylists().map { folder(PLAYLIST + it.id, it.name) }
            parentId.startsWith(PLAYLIST) -> {
                val id = parentId.removePrefix(PLAYLIST).toLongOrNull() ?: -1
                val name = c.db.playlists().allPlaylists().firstOrNull { it.id == id }?.name ?: "Playlist"
                songs(parentId, name, c.db.playlists().videosList(id).map { it.toVideo() })
            }
            parentId == DOWNLOADS -> c.db.downloads().all().first().filter { it.status == DownloadEntity.DONE }.map(::download)
            else -> emptyList()
        }
        LibraryResult.ofItemList(paged(items, page, pageSize), params)
    }

    override fun onSearch(
        session: MediaLibrarySession, browser: MediaSession.ControllerInfo, query: String, params: LibraryParams?,
    ): ListenableFuture<LibraryResult<Void>> {
        c.scope.launch {
            val n = runCatching { search(query).size }.getOrDefault(0)
            session.notifySearchResultChanged(browser, query, n, params)
        }
        return Futures.immediateFuture(LibraryResult.ofVoid())
    }

    override fun onGetSearchResult(
        session: MediaLibrarySession, browser: MediaSession.ControllerInfo, query: String,
        page: Int, pageSize: Int, params: LibraryParams?,
    ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> = async {
        val key = SEARCH + query
        val found = lists[key] ?: search(query)
        LibraryResult.ofItemList(paged(found.map { song(key, it) }, page, pageSize), params)
    }

    /**
     * Items a controller asks to play. Most carry one of this library's ids; a voice request
     * ("play … on Stream Tube") carries only its words, so it becomes the first search result.
     */
    override fun onAddMediaItems(
        mediaSession: MediaSession, controller: MediaSession.ControllerInfo, mediaItems: MutableList<MediaItem>,
    ): ListenableFuture<MutableList<MediaItem>> {
        val query = mediaItems.singleOrNull()?.takeIf { it.mediaId.isBlank() }?.requestMetadata?.searchQuery
        if (query.isNullOrBlank()) return Futures.immediateFuture(mediaItems)
        return async {
            val found = search(query)
            found.firstOrNull()?.let { mutableListOf(song(SEARCH + query, it)) } ?: mutableListOf()
        }
    }

    /** Plays what a controller set: the picked song, with the rest of its list after it. */
    fun play(items: List<MediaItem>, startIndex: Int) {
        val item = items.getOrNull(startIndex) ?: items.firstOrNull() ?: return
        if (item.mediaId.startsWith(DOWNLOAD)) {
            val id = item.mediaId.removePrefix(DOWNLOAD).toLongOrNull() ?: return
            c.scope.launch {
                val d = c.db.downloads().get(id) ?: return@launch
                val uri = c.downloads.uriFor(d) ?: return@launch
                c.player.playOffline(VideoItem(id = d.videoId, title = d.title, channelName = d.channelName, thumbnail = d.thumbnail, durationSec = d.durationSec), uri)
            }
            return
        }
        val (parent, id) = split(item.mediaId)
        if (id.isBlank()) return
        val list = lists[parent].orEmpty()
        val video = list.firstOrNull { it.id == id }
            ?: VideoItem(id = id, title = item.mediaMetadata.title?.toString().orEmpty(), channelName = item.mediaMetadata.artist?.toString().orEmpty())
        if (list.size > 1) c.player.play(video, list, titles[parent]) else c.player.play(video)
    }

    private suspend fun search(query: String): List<VideoItem> {
        // YouTube Music's songs first; plain video search when that finds nothing.
        val songs = runCatching { c.youtube.search(query, SearchFilter.Music).items.filterIsInstance<VideoItem>() }.getOrDefault(emptyList())
        val found = songs.ifEmpty { c.youtube.search(query, SearchFilter.Videos).items.filterIsInstance<VideoItem>() }
            .filter { !it.isShort && !it.isUpcoming }
        lists[SEARCH + query] = found
        titles[SEARCH + query] = query
        return found
    }

    private fun songs(parent: String, title: String, videos: List<VideoItem>): List<MediaItem> {
        val playable = videos.filter { !it.isShort && !it.isUpcoming }
        lists[parent] = playable
        titles[parent] = title
        return playable.map { song(parent, it) }
    }

    private fun folder(id: String, title: String) = MediaItem.Builder().setMediaId(id).setMediaMetadata(
        MediaMetadata.Builder().setTitle(title).setIsBrowsable(true).setIsPlayable(false)
            .setMediaType(MediaMetadata.MEDIA_TYPE_FOLDER_MIXED).build()
    ).build()

    private fun song(parent: String, v: VideoItem) = MediaItem.Builder().setMediaId(parent + SEP + v.id).setMediaMetadata(
        MediaMetadata.Builder().setTitle(v.title).setArtist(v.channelName).setIsBrowsable(false).setIsPlayable(true)
            .setMediaType(MediaMetadata.MEDIA_TYPE_MUSIC)
            .apply { artwork(v.thumbnail)?.let(::setArtworkUri) }
            .apply { if (v.durationSec > 0) setDurationMs(v.durationSec * 1000) }
            .build()
    ).build()

    private fun download(d: DownloadEntity) = MediaItem.Builder().setMediaId(DOWNLOAD + d.id).setMediaMetadata(
        MediaMetadata.Builder().setTitle(d.title).setArtist(d.channelName).setIsBrowsable(false).setIsPlayable(true)
            .setMediaType(MediaMetadata.MEDIA_TYPE_MUSIC)
            .apply { artwork(d.thumbnail)?.let(::setArtworkUri) }
            .build()
    ).build()

    /** Car screens can't fetch web images in lists: they get them from this app's artwork provider. */
    private fun artwork(url: String): Uri? = url.takeIf { it.startsWith("https://") }?.let { ArtworkProvider.uriFor(context, it) }

    private fun <T> async(block: suspend () -> T): ListenableFuture<T> {
        val f = SettableFuture.create<T>()
        c.scope.launch {
            try { f.set(block()) } catch (e: Throwable) { f.setException(e) }
        }
        return f
    }

    private fun paged(items: List<MediaItem>, page: Int, pageSize: Int): ImmutableList<MediaItem> =
        ImmutableList.copyOf(if (pageSize <= 0 || pageSize == Int.MAX_VALUE) items else items.drop(page * pageSize).take(pageSize))

    private fun split(mediaId: String): Pair<String, String> {
        val i = mediaId.lastIndexOf(SEP)
        return if (i < 0) "" to mediaId else mediaId.substring(0, i) to mediaId.substring(i + 1)
    }

    companion object {
        private const val ROOT = "root"
        private const val MUSIC = "music"
        private const val HISTORY = "history"
        private const val PLAYLISTS = "playlists"
        private const val PLAYLIST = "playlist:"
        private const val DOWNLOADS = "downloads"
        private const val DOWNLOAD = "dl:"
        private const val SEARCH = "search:"
        private const val SEP = "|"
        /** Android Auto, and the media centre of cars running Android Automotive. */
        private val CAR_PACKAGES = setOf("com.google.android.projection.gearhead", "com.android.car.media", "com.google.android.carassistant")
    }
}
