package com.streamtube.app.ui.screens.library

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.filled.MoreVert
import androidx.compose.material.icons.outlined.AccountCircle
import com.streamtube.app.R
import com.streamtube.app.ui.components.Avatar
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material.icons.outlined.Download
import androidx.compose.material.icons.outlined.History
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material.icons.outlined.Subscriptions
import androidx.compose.material.icons.outlined.ThumbUp
import androidx.compose.material.icons.outlined.WatchLater
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.streamtube.app.data.account.AccountRepository
import com.streamtube.app.data.db.AppDatabase
import com.streamtube.app.ui.LocalAccount
import com.streamtube.app.ui.localPlaylistTitle
import com.streamtube.app.ui.LocalActions
import com.streamtube.app.ui.LocalContainer
import com.streamtube.app.ui.LocalSettings
import com.streamtube.app.ui.components.HideOnScrollScaffold
import com.streamtube.app.ui.components.MainTopBar
import com.streamtube.app.ui.components.NameDialog
import com.streamtube.app.ui.components.PlaylistCover
import com.streamtube.app.ui.components.PlaylistThumb
import com.streamtube.app.ui.components.SectionHeader
import com.streamtube.app.ui.components.VideoThumbnail
import com.streamtube.app.ui.theme.StreamTubeTheme
import kotlinx.coroutines.launch

@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
/** The "You" tab: history, playlists, downloads and subscriptions. */
@Composable
fun LibraryScreen(repository: AccountRepository = LocalContainer.current.account) {
    val c = LocalContainer.current
    val account = LocalAccount.current
    val actions = LocalActions.current
    val settings = LocalSettings.current
    val history by c.library.history.collectAsState(null)
    val playlists by c.library.playlists.collectAsState(emptyList())
    val saved by c.library.savedPlaylists.collectAsState(emptyList())
    val progress by c.library.progress.collectAsState(emptyMap())
    val downloads by c.downloads.downloads.collectAsState(emptyList())
    val subs by c.library.subscriptions.collectAsState(emptyList())
    var creating by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()

    val listState = androidx.compose.foundation.lazy.rememberLazyListState()
    // The rows reorder as things are watched and saved: show them from their start, like YouTube.
    val historyRow = androidx.compose.foundation.lazy.rememberLazyListState()
    val playlistRow = androidx.compose.foundation.lazy.rememberLazyListState()
    val historyHead = history?.firstOrNull()?.videoId
    androidx.compose.runtime.LaunchedEffect(historyHead) { historyRow.scrollToItem(0) }
    val playlistOrder = playlists.map { it.id }
    androidx.compose.runtime.LaunchedEffect(playlistOrder) { playlistRow.scrollToItem(0) }
    val syncing by c.accountSync.running.collectAsState()
    var refreshing by remember { mutableStateOf(false) }
    com.streamtube.app.ui.OnTabReselect(com.streamtube.app.ui.LibraryRoute) { listState.animateScrollToItem(0) }
    val refresh: () -> Unit = {
        if (!refreshing) {
            refreshing = true
            scope.launch {
                try {
                    if (account != null) c.accountSync.sync()
                    else kotlinx.coroutines.delay(400)
                } finally { refreshing = false }
            }
        }
    }

    HideOnScrollScaffold(header = { MainTopBar() }) { padding ->
      com.streamtube.app.ui.components.RefreshBox(refreshing || syncing, refresh, padding.calculateTopPadding(), Modifier.fillMaxSize()) {
        LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = PaddingValues(top = padding.calculateTopPadding(), bottom = 24.dp)) {
            item(key = "account") { AccountHeader(account) { actions.openAccount() } }
            item(key = "history") {
                SectionHeader("History", action = "View all", onAction = { actions.openHistory() })
                val list = history.orEmpty().take(20)
                when {
                    history == null -> Spacer(Modifier.height(120.dp))
                    list.isEmpty() -> Text(
                        if (settings.saveWatchHistory) "Videos you watch will show up here." else "Watch history is paused.",
                        style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
                    )
                    else -> LazyRow(state = historyRow, contentPadding = PaddingValues(horizontal = 12.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        items(list, key = { it.videoId }) { h ->
                            val v = h.toVideo()
                            Column(
                                Modifier.width(160.dp).clip(RoundedCornerShape(8.dp))
                                    .combinedClickable(onClick = { actions.playVideo(v) }, onLongClick = { actions.showVideoMenu(v, fromHistory = true) })
                                    .animateItem(),
                            ) {
                                VideoThumbnail(v, Modifier.fillMaxWidth(), shape = RoundedCornerShape(8.dp), progress = progress[v.id] ?: 0f)
                                Row {
                                    Column(Modifier.weight(1f).padding(top = 6.dp)) {
                                        Text(v.title, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                                        Text(v.channelName, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    }
                                    Icon(
                                        Icons.Filled.MoreVert, "More actions",
                                        Modifier.padding(top = 4.dp).size(28.dp).clip(CircleShape).clickable { actions.showVideoMenu(v, fromHistory = true) }.padding(4.dp),
                                    )
                                }
                            }
                        }
                    }
                }
                Spacer(Modifier.height(8.dp))
            }
            item(key = "playlists-header") {
                SectionHeader("Playlists", action = "New", onAction = { creating = true })
            }
            item(key = "playlists") {
                LazyRow(state = playlistRow, contentPadding = PaddingValues(horizontal = 12.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    items(playlists, key = { "l" + it.id }) { p ->
                        if (account != null && p.id == AppDatabase.WATCH_LATER) {
                            PlaylistTile(
                                title = stringResource(R.string.watch_later),
                                detail = "YouTube",
                                onClick = { actions.openPlaylist("https://www.youtube.com/playlist?list=WL") },
                            ) {
                                val cover = repository.watchLaterCover.collectAsState().value
                                if (cover?.thumbnail == null) WatchLaterThumb(count = cover?.count)
                                else PlaylistThumb(url = cover.thumbnail, count = cover.count)
                            }
                        } else {
                            PlaylistTile(
                                title = localPlaylistTitle(id = p.id, name = p.name),
                                detail = stringResource(if (p.system != 0) R.string.playlist_private_auto else R.string.playlist_private),
                                onClick = { actions.openLocalPlaylist(p.id) },
                            ) { PlaylistThumb(url = p.thumbnail, count = p.count.toLong()) }
                        }
                    }
                    items(saved, key = { "s" + it.url }) { p ->
                        PlaylistTile(title = p.name, detail = p.uploader, onClick = { actions.openPlaylist(p.url) }) {
                            PlaylistThumb(url = p.thumbnail, count = p.count)
                        }
                    }
                    item(key = "new") { NewPlaylistTile { creating = true } }
                }
                Spacer(Modifier.height(12.dp))
            }
            item(key = "links") {
                Column {
                    LibraryLink(Icons.Outlined.History, "History", null) { actions.openHistory() }
                    val localCount = if (account == null) 0 else playlists.firstOrNull { it.id == AppDatabase.WATCH_LATER }?.count ?: 0
                    if (localCount > 0) {
                        LibraryLink(
                            icon = Icons.Outlined.WatchLater,
                            label = localPlaylistTitle(id = AppDatabase.WATCH_LATER),
                            detail = pluralStringResource(R.plurals.playlist_video_count, localCount, localCount),
                            onClick = { actions.openLocalPlaylist(AppDatabase.WATCH_LATER) },
                        )
                    }
                    LibraryLink(
                        icon = Icons.Outlined.ThumbUp,
                        label = stringResource(R.string.liked_videos),
                        detail = playlists.firstOrNull { it.id == AppDatabase.LIKED }?.count?.let { pluralStringResource(R.plurals.playlist_video_count, it, it) },
                        onClick = { actions.openLocalPlaylist(AppDatabase.LIKED) },
                    )
                    LibraryLink(Icons.Outlined.Download, "Downloads", downloads.size.takeIf { it > 0 }?.let { "$it ${if (it == 1) "file" else "files"}" }) { actions.openDownloads() }
                    LibraryLink(Icons.Outlined.Subscriptions, "Subscriptions", subs.size.takeIf { it > 0 }?.let { "$it channels" }) { actions.openSubscriptionsManager() }
                    LibraryLink(Icons.Outlined.Settings, "Settings", null) { actions.openSettings() }
                }
            }
        }
      }
    }
    if (creating) NameDialog("New playlist", "", "Create", onDismiss = { creating = false }) { name ->
        creating = false
        scope.launch {
            val id = c.library.createPlaylist(name)
            actions.toast("Created \"$name\"", "Open") { actions.openLocalPlaylist(id) }
        }
    }
}

/** The account at the top of the You tab, like YouTube's: avatar, name and handle, or a sign-in prompt. */
@Composable
private fun AccountHeader(account: com.streamtube.app.data.account.AccountInfo?, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (account != null) {
            Avatar(account.avatar, 64.dp)
        } else {
            Box(Modifier.size(64.dp).clip(CircleShape).background(StreamTubeTheme.extra.chip), contentAlignment = Alignment.Center) {
                Icon(Icons.Outlined.AccountCircle, null, Modifier.size(36.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        Spacer(Modifier.width(16.dp))
        Column(Modifier.weight(1f)) {
            Text(account?.name ?: "You're not signed in", style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                account?.let { listOfNotNull(it.handle, "Manage account").joinToString(" · ") } ?: "Sign in to like, subscribe and comment ›",
                style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun PlaylistTile(title: String, detail: String, onClick: () -> Unit, thumbnail: @Composable () -> Unit) {
    Column(modifier = Modifier.width(160.dp).clip(RoundedCornerShape(8.dp)).clickable(onClick = onClick)) {
        thumbnail()
        Spacer(modifier = Modifier.height(6.dp))
        Text(text = title, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis)
        Text(text = detail, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun WatchLaterThumb(count: Long?) {
    val colors = MaterialTheme.colorScheme
    PlaylistCover(count = count) {
        Icon(
            imageVector = Icons.Outlined.WatchLater, contentDescription = null, tint = colors.onPrimaryContainer,
            modifier = Modifier.matchParentSize()
                .background(Brush.linearGradient(listOf(colors.primaryContainer, colors.surfaceVariant)))
                .wrapContentSize().size(44.dp),
        )
    }
}

@Composable
private fun NewPlaylistTile(onClick: () -> Unit) {
    Column(Modifier.width(160.dp).clip(RoundedCornerShape(8.dp)).clickable(onClick = onClick)) {
        Box(
            Modifier.fillMaxWidth().aspectRatio(16f / 9f).clip(RoundedCornerShape(8.dp)).background(StreamTubeTheme.extra.chip),
            contentAlignment = Alignment.Center,
        ) { Icon(Icons.Outlined.Add, null, Modifier.size(32.dp)) }
        Spacer(Modifier.height(6.dp))
        Text("New playlist", style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium)
    }
}

@Composable
internal fun LibraryLink(icon: ImageVector, label: String, detail: String?, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, null)
        Spacer(Modifier.width(24.dp))
        Text(label, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
        if (detail != null) Text(detail, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

