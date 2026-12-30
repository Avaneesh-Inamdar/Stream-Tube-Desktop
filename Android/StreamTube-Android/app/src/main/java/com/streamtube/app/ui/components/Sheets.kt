package com.streamtube.app.ui.components

import com.streamtube.app.R as AppR
import com.streamtube.app.appText

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.PlaylistAdd
import androidx.compose.material.icons.automirrored.outlined.QueueMusic
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material.icons.outlined.Block
import androidx.compose.material.icons.outlined.NotInterested
import androidx.compose.material.icons.outlined.CheckBox
import androidx.compose.material.icons.outlined.CheckBoxOutlineBlank
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.Download
import androidx.compose.material.icons.outlined.Headphones
import androidx.compose.material.icons.outlined.Person
import androidx.compose.material.icons.automirrored.outlined.PlaylistPlay
import androidx.compose.material.icons.outlined.Share
import androidx.compose.material.icons.outlined.WatchLater
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.streamtube.app.data.db.AppDatabase
import com.streamtube.app.data.model.VideoItem
import com.streamtube.app.ui.LocalActions
import com.streamtube.app.ui.LocalContainer
import com.streamtube.app.ui.LocalSettings
import kotlinx.coroutines.launch

/** Long-press / three-dot menu of a video. */
@Composable
fun VideoMenuSheet(
    video: VideoItem,
    playlistId: Long?,
    fromHistory: Boolean = false,
    onDismiss: () -> Unit,
    onSave: () -> Unit,
    onDownload: () -> Unit,
) {
    val c = LocalContainer.current
    val actions = LocalActions.current
    // Actions run on the app scope (c.scope): each item closes the menu, which would cancel a scope of its own first.
    val playing = c.player.state.collectAsState().value.current != null
    val branding = rememberBranding(video)
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = androidx.compose.material3.rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            VideoThumbnail(video, Modifier.width(112.dp), shape = RoundedCornerShape(8.dp), thumbnailOverride = branding.thumbnail, showBadges = false)
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(branding.title ?: video.title, style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Text(video.channelName, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1)
            }
        }
        Hairline(Modifier.padding(vertical = 6.dp))
        Column(Modifier.navigationBarsPadding().padding(bottom = 8.dp)) {
            if (playlistId != null) {
                val liked = playlistId == com.streamtube.app.data.db.AppDatabase.LIKED
                val watchLater = playlistId == com.streamtube.app.data.db.AppDatabase.WATCH_LATER
                val label = when { liked -> appText(AppR.string.ui_remove_from_liked_videos); watchLater -> appText(AppR.string.ui_remove_from_watch_later); else -> appText(AppR.string.ui_remove_from_playlist) }
                MenuItem(Icons.Outlined.Delete, label) {
                    c.scope.launch {
                        val msg = if (liked) c.engagement.rate(video, com.streamtube.app.data.Rating.None)
                        else { c.library.removeFromPlaylist(playlistId, video.id); null }
                        actions.toast(msg ?: appText(AppR.string.ui_removed), if (msg == null) appText(AppR.string.ui_undo) else null) {
                            c.scope.launch {
                                if (liked) c.engagement.rate(video, com.streamtube.app.data.Rating.Liked)
                                else c.library.addToPlaylist(playlistId, video)
                            }
                        }
                    }
                    onDismiss()
                }
            }
            if (playing) {
                MenuItem(Icons.AutoMirrored.Outlined.QueueMusic, appText(AppR.string.ui_play_next_in_queue)) { c.player.addToQueue(video, next = true); actions.toast(appText(AppR.string.ui_playing_next)); onDismiss() }
                MenuItem(Icons.AutoMirrored.Outlined.PlaylistPlay, appText(AppR.string.ui_add_to_queue)) { c.player.addToQueue(video, next = false); actions.toast(appText(AppR.string.ui_added_to_queue)); onDismiss() }
            }
            MenuItem(Icons.Outlined.Headphones, appText(AppR.string.ui_play_as_audio)) {
                actions.playVideo(video)
                c.player.setAudioOnly(true)
                onDismiss()
            }
            MenuItem(Icons.Outlined.WatchLater, appText(AppR.string.ui_save_to_watch_later)) {
                c.scope.launch {
                    val added = c.library.toggleWatchLater(video)
                    actions.toast(if (added) appText(AppR.string.ui_saved_to_watch_later) else appText(AppR.string.ui_removed_from_watch_later))
                }
                onDismiss()
            }
            MenuItem(Icons.AutoMirrored.Outlined.PlaylistAdd, appText(AppR.string.ui_save_to_playlist)) { onDismiss(); onSave() }
            if (!video.isLive) MenuItem(Icons.Outlined.Download, appText(AppR.string.ui_download)) { onDismiss(); onDownload() }
            MenuItem(Icons.Outlined.Share, appText(AppR.string.ui_share)) { actions.share(video.title, video.url); onDismiss() }
            if (!fromHistory) MenuItem(Icons.Outlined.NotInterested, appText(AppR.string.ui_not_interested)) {
                val id = video.id
                c.scope.launch {
                    c.settings.edit { it[com.streamtube.app.data.prefs.K.notInterested] = (it[com.streamtube.app.data.prefs.K.notInterested] ?: emptySet()) + id }
                    actions.toast(appText(AppR.string.ui_video_removed_you_won_t_see_it_in), appText(AppR.string.ui_undo)) {
                        c.scope.launch { c.settings.edit { it[com.streamtube.app.data.prefs.K.notInterested] = (it[com.streamtube.app.data.prefs.K.notInterested] ?: emptySet()) - id } }
                    }
                }
                onDismiss()
            }
            if (video.channelUrl.isNotBlank()) {
                MenuItem(Icons.Outlined.Person, appText(AppR.string.ui_go_to_channel)) { actions.openChannel(video.channelUrl, video.channelName); onDismiss() }
                MenuItem(Icons.Outlined.Block, appText(AppR.string.ui_don_t_recommend_channel)) {
                    c.scope.launch { c.library.block(video.channelUrl, video.channelName) }
                    actions.toast(appText(AppR.string.ui_1_is_blocked_unblock_it_in_settings_feed, video.channelName))
                    onDismiss()
                }
            }
            if (fromHistory) MenuItem(Icons.Outlined.Delete, appText(AppR.string.ui_remove_from_watch_history)) {
                c.scope.launch {
                    val entry = c.db.history().get(video.id)
                    c.library.removeFromHistory(video.id)
                    if (entry != null) actions.toast(appText(AppR.string.ui_removed_from_watch_history), appText(AppR.string.ui_undo)) { c.scope.launch { c.db.history().upsert(entry) } }
                }
                onDismiss()
            }
        }
    }
}

@Composable
fun MenuItem(icon: ImageVector, label: String, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp).pressable(onClick = onClick, sink = 0.985f, corner = 10.dp).padding(horizontal = 12.dp, vertical = 13.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(icon, null)
        Spacer(Modifier.width(20.dp))
        Text(label, style = MaterialTheme.typography.bodyLarge)
    }
}

/** Pick local playlists for a video, or create a new one. */
@Composable
fun SaveToPlaylistSheet(video: VideoItem, onDismiss: () -> Unit) {
    val c = LocalContainer.current
    val actions = LocalActions.current
    val scope = rememberCoroutineScope()
    val playlists by c.library.playlists.collectAsState(emptyList())
    var member by remember { mutableStateOf<Set<Long>>(emptySet()) }
    var creating by remember { mutableStateOf(false) }
    LaunchedEffect(video.id) { member = c.library.playlistsContaining(video.id) }
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Text(appText(AppR.string.ui_save_video_to), style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp))
        LazyColumn(Modifier.navigationBarsPadding()) {
            items(playlists.filter { it.id != AppDatabase.LIKED }, key = { it.id }) { p ->
                val on = p.id in member
                Row(
                    Modifier.fillMaxWidth().clickable {
                        scope.launch {
                            if (on) c.library.removeFromPlaylist(p.id, video.id) else c.library.addToPlaylist(p.id, video)
                            member = c.library.playlistsContaining(video.id)
                            actions.toast(if (on) appText(AppR.string.ui_removed_from_1, p.name) else appText(AppR.string.ui_saved_to_1, p.name))
                        }
                    }.padding(horizontal = 20.dp, vertical = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(if (on) Icons.Outlined.CheckBox else Icons.Outlined.CheckBoxOutlineBlank, null, tint = if (on) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant)
                    Spacer(Modifier.width(20.dp))
                    Text(p.name, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
                    Text("${p.count}", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
            item { MenuItem(Icons.Outlined.Add, appText(AppR.string.ui_new_playlist)) { creating = true } }
        }
    }
    if (creating) NameDialog(appText(AppR.string.ui_new_playlist), "", appText(AppR.string.ui_create), onDismiss = { creating = false }) { name ->
        scope.launch {
            val id = c.library.createPlaylist(name)
            c.library.addToPlaylist(id, video)
            member = c.library.playlistsContaining(video.id)
            actions.toast(appText(AppR.string.ui_saved_to_1, name))
        }
        creating = false
    }
}

@Composable
fun NameDialog(title: String, initial: String, confirm: String, onDismiss: () -> Unit, onConfirm: (String) -> Unit) {
    var text by remember { mutableStateOf(initial) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = { OutlinedTextField(text, { text = it }, singleLine = true, label = { Text(appText(AppR.string.ui_name)) }, modifier = Modifier.fillMaxWidth()) },
        confirmButton = { TextButton(onClick = { onConfirm(text.trim()) }, enabled = text.isNotBlank()) { Text(confirm) } },
        dismissButton = { TextButton(onClick = onDismiss) { Text(appText(AppR.string.ui_cancel)) } },
    )
}

/** Quality picker before a download starts. */
@Composable
fun DownloadDialog(video: VideoItem, onDismiss: () -> Unit) {
    val c = LocalContainer.current
    val s = LocalSettings.current
    val actions = LocalActions.current
    val qualities = listOf(2160, 1440, 1080, 720, 480, 360, 240, 144)
    var quality by remember { mutableIntStateOf(s.dlQuality) }
    var audio by remember { mutableStateOf(s.dlAudioOnly) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(appText(AppR.string.ui_download)) },
        text = {
            Column {
                Text(video.title, style = MaterialTheme.typography.bodyMedium, maxLines = 2, overflow = TextOverflow.Ellipsis, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Row(Modifier.fillMaxWidth().clickable { audio = !audio }.padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(appText(AppR.string.ui_audio_only_m4a), modifier = Modifier.weight(1f))
                    Switch(audio, { audio = it })
                }
                if (!audio) qualities.forEach { q ->
                    Row(Modifier.fillMaxWidth().clickable { quality = q }, verticalAlignment = Alignment.CenterVertically) {
                        RadioButton(quality == q, { quality = q })
                        Text(if (q >= 2160) "${q}p (4K)" else "${q}p")
                    }
                }
                Text(
                    appText(AppR.string.ui_if_a_quality_isn_t_available_the_closest),
                    style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(top = 6.dp),
                )
            }
        },
        confirmButton = {
            TextButton(onClick = {
                // The app scope: closing the dialog would cancel a scope of its own before the download is queued.
                c.scope.launch { c.downloads.enqueue(video, audio, quality) }
                actions.toast(appText(AppR.string.ui_download_started), appText(AppR.string.ui_view)) { actions.openDownloads() }
                onDismiss()
            }) { Text(appText(AppR.string.ui_download)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(appText(AppR.string.ui_cancel)) } },
    )
}
