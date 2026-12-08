package com.streamtube.app.player

import android.app.PendingIntent
import android.content.Intent
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.session.MediaLibraryService
import androidx.media3.session.MediaSession
import com.streamtube.app.MainActivity
import com.streamtube.app.StreamTubeApp

/**
 * Publishes the shared player as a media session: notification controls, lock screen,
 * Bluetooth buttons and background playback. It is also a media library, so Android Auto
 * (and Android Automotive cars) can browse music, history, playlists and downloads, search,
 * and play from them.
 */
class PlaybackService : MediaLibraryService() {
    private var session: MediaLibrarySession? = null

    override fun onCreate() {
        super.onCreate()
        val container = (application as StreamTubeApp).container
        val manager = container.player
        val library = CarLibrary(this, container)
        val forwarding = QueuePlayer(manager.player, manager, library)
        val open = PendingIntent.getActivity(
            this, 0,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP).putExtra(MainActivity.EXTRA_OPEN_PLAYER, true),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
        session = MediaLibrarySession.Builder(this, forwarding, library).setSessionActivity(open).build()
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaLibrarySession? = session

    override fun onTaskRemoved(rootIntent: Intent?) {
        val p = session?.player
        if (p == null || !p.playWhenReady || p.mediaItemCount == 0) stopSelf()
    }

    override fun onDestroy() {
        (application as StreamTubeApp).container.player.carConnected = false
        session?.run { release() }
        session = null
        super.onDestroy()
    }
}

/**
 * Routes next / previous from the notification to the app's own queue, and what a media
 * controller (Android Auto) asks to play to the app's player, which loads YouTube's streams.
 */
private class QueuePlayer(player: Player, private val manager: PlayerManager, private val library: CarLibrary) : ForwardingPlayer(player) {
    override fun getAvailableCommands(): Player.Commands = super.getAvailableCommands().buildUpon()
        .add(Player.COMMAND_SEEK_TO_NEXT).add(Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM)
        .add(Player.COMMAND_SEEK_TO_PREVIOUS).add(Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM)
        .add(Player.COMMAND_SET_MEDIA_ITEM).add(Player.COMMAND_CHANGE_MEDIA_ITEMS)
        .build()

    override fun isCommandAvailable(command: Int): Boolean = when (command) {
        Player.COMMAND_SEEK_TO_NEXT, Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM,
        Player.COMMAND_SEEK_TO_PREVIOUS, Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
        Player.COMMAND_SET_MEDIA_ITEM, Player.COMMAND_CHANGE_MEDIA_ITEMS -> true
        else -> super.isCommandAvailable(command)
    }

    override fun hasNextMediaItem() = manager.state.value.hasNext
    override fun hasPreviousMediaItem() = manager.state.value.hasPrevious
    override fun seekToNext() = manager.next()
    override fun seekToNextMediaItem() = manager.next()
    override fun seekToPrevious() = manager.previous()
    override fun seekToPreviousMediaItem() = manager.previous()

    // What a controller picks goes through the app's player, never straight into ExoPlayer:
    // the library's items are ids, and the app builds the streams for them.
    override fun setMediaItems(mediaItems: MutableList<MediaItem>) = library.play(mediaItems, 0)
    override fun setMediaItems(mediaItems: MutableList<MediaItem>, resetPosition: Boolean) = library.play(mediaItems, 0)
    override fun setMediaItems(mediaItems: MutableList<MediaItem>, startIndex: Int, startPositionMs: Long) = library.play(mediaItems, startIndex)
    override fun setMediaItem(mediaItem: MediaItem) = library.play(listOf(mediaItem), 0)
    override fun setMediaItem(mediaItem: MediaItem, startPositionMs: Long) = library.play(listOf(mediaItem), 0)
    override fun setMediaItem(mediaItem: MediaItem, resetPosition: Boolean) = library.play(listOf(mediaItem), 0)

    /** While the app is still fetching the stream there is nothing to prepare; it prepares the player itself. */
    override fun prepare() {
        if (manager.state.value.loading || wrappedPlayer.mediaItemCount == 0) return
        super.prepare()
    }

    override fun play() {
        if (manager.state.value.loading || wrappedPlayer.mediaItemCount == 0) return
        super.play()
    }
}
