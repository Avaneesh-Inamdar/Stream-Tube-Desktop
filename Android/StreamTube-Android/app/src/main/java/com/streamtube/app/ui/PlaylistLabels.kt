package com.streamtube.app.ui

import android.content.res.Resources
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import com.streamtube.app.R
import com.streamtube.app.data.db.AppDatabase

@Composable
internal fun localPlaylistTitle(id: Long, name: String = "") = when (id) {
    AppDatabase.WATCH_LATER -> stringResource(if (LocalAccount.current == null) R.string.watch_later else R.string.watch_later_device)
    AppDatabase.LIKED -> stringResource(R.string.liked_videos)
    else -> name
}

internal fun Resources.playlistEditMessage(added: Boolean, title: String): String =
    getString(if (added) R.string.playlist_saved_to else R.string.playlist_removed_from, title)
