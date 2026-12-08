package com.streamtube.app.ui.screens.watch

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.LocalIndication
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.ThumbUp
import androidx.compose.material.icons.outlined.OndemandVideo
import androidx.compose.material.icons.outlined.ThumbUp
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import coil3.compose.rememberAsyncImagePainter
import com.streamtube.app.data.Rating
import com.streamtube.app.data.model.VideoItem
import com.streamtube.app.player.PlayerManager
import com.streamtube.app.player.PlayerState
import com.streamtube.app.ui.LocalSettings
import com.streamtube.app.util.Format

/**
 * TV music mode's "Now playing", like YouTube Music's: the song's cover art over a blurred copy
 * of it, the controls under the title, and what plays next beside it. Songs follow each other
 * without the Up next countdown.
 */
@Composable
internal fun TvNowPlaying(
    manager: PlayerManager,
    state: PlayerState,
    vm: WatchViewModel,
    /** Back to the video. */
    onShowVideo: () -> Unit,
    /** The play button, where the remote's focus starts. */
    playFocus: FocusRequester,
    modifier: Modifier = Modifier,
) {
    val current = state.current ?: return
    val settings = LocalSettings.current
    val progress by manager.progress.collectAsState()
    val rating by vm.rating.collectAsState()

    // A mix plays on like an album: no countdown between songs.
    LaunchedEffect(state.autoplayIn > 0) {
        if (state.autoplayIn > 0) { manager.cancelAutoplay(); manager.next() }
    }

    // The focus ring in the app's accent: the white one would vanish on the white play button.
    val ring = com.streamtube.app.ui.TvFocusIndication(MaterialTheme.colorScheme.primary)
    CompositionLocalProvider(LocalIndication provides ring) {
    Box(modifier.fillMaxSize().background(Color.Black)) {
        Cover(current.id, Modifier.fillMaxSize().blur(48.dp), alpha = 0.55f)
        Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.55f)))

        Row(Modifier.fillMaxSize().padding(horizontal = 48.dp, vertical = 36.dp)) {
            Column(Modifier.weight(1f).fillMaxHeight(), verticalArrangement = Arrangement.Center) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Cover(current.id, Modifier.size(210.dp).clip(RoundedCornerShape(12.dp)))
                    Spacer(Modifier.width(28.dp))
                    Column(Modifier.weight(1f)) {
                        Text(
                            state.queueTitle?.let { "Playing from $it" } ?: "Now playing",
                            color = Color.White.copy(alpha = 0.6f), fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        )
                        Spacer(Modifier.height(6.dp))
                        Text(
                            state.details?.title ?: current.title, color = Color.White, fontSize = 26.sp, lineHeight = 32.sp,
                            fontWeight = FontWeight.Bold, maxLines = 3, overflow = TextOverflow.Ellipsis,
                        )
                        Spacer(Modifier.height(6.dp))
                        Text(
                            state.details?.channelName ?: current.channelName, color = Color.White.copy(alpha = 0.75f),
                            fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
                Spacer(Modifier.height(28.dp))

                // The seek bar takes the focus too; left and right seek from it.
                var seekFocused by remember { mutableStateOf(false) }
                Seekbar(
                    positionMs = progress.positionMs, bufferedMs = progress.bufferedMs, durationMs = progress.durationMs,
                    segments = if (settings.sbEnabled) state.segments else emptyList(),
                    chapters = emptyList(), showThumb = seekFocused,
                    onScrub = {}, onSeek = { manager.seekTo(it) },
                    modifier = Modifier.clip(RoundedCornerShape(8.dp))
                        .background(if (seekFocused) Color.White.copy(alpha = 0.14f) else Color.Transparent)
                        .padding(horizontal = 8.dp)
                        .onFocusChanged { seekFocused = it.isFocused }
                        .onKeyEvent { e ->
                            if (e.type != KeyEventType.KeyDown || state.current?.isLive == true) return@onKeyEvent false
                            when (e.key) {
                                Key.DirectionLeft -> { manager.seekBy(-10_000); true }
                                Key.DirectionRight -> { manager.seekBy(10_000); true }
                                else -> false
                            }
                        }
                        .focusable(),
                )
                Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp)) {
                    Text(Format.position(progress.positionMs), color = Color.White.copy(alpha = 0.7f), fontSize = 13.sp)
                    Spacer(Modifier.weight(1f))
                    if (progress.durationMs > 0) Text(Format.position(progress.durationMs), color = Color.White.copy(alpha = 0.7f), fontSize = 13.sp)
                }
                Spacer(Modifier.height(14.dp))

                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    RoundButton(Icons.Filled.SkipPrevious, "Previous", 52.dp) { manager.previous() }
                    RoundButton(
                        if (state.isPlaying) Icons.Filled.Pause else Icons.Filled.PlayArrow, if (state.isPlaying) "Pause" else "Play", 68.dp,
                        filled = true, modifier = Modifier.focusRequester(playFocus),
                    ) { manager.togglePlay() }
                    RoundButton(Icons.Filled.SkipNext, "Next", 52.dp, enabled = state.hasNext) { manager.next() }
                    Spacer(Modifier.width(10.dp))
                    RoundButton(if (rating == Rating.Liked) Icons.Filled.ThumbUp else Icons.Outlined.ThumbUp, "Like", 52.dp) { vm.toggleLike() }
                    RoundButton(Icons.Outlined.OndemandVideo, "Show video", 52.dp, onClick = onShowVideo)
                }
            }
            Spacer(Modifier.width(40.dp))
            // The song picked leaves the list, so the remote's focus goes back to the play button.
            UpNext(state, manager, onPicked = { runCatching { playFocus.requestFocus() } }, Modifier.width(340.dp).fillMaxHeight())
        }
    }
    }
}

/** The song's cover: its full-resolution frame, else the medium one (both 16:9 without bars), cropped square. */
@Composable
private fun Cover(id: String, modifier: Modifier, alpha: Float = 1f) {
    AsyncImage(
        model = VideoItem.maxThumbnailFor(id), contentDescription = null, contentScale = ContentScale.Crop, alpha = alpha,
        error = rememberAsyncImagePainter("https://i.ytimg.com/vi/$id/mqdefault.jpg"),
        modifier = modifier,
    )
}

@Composable
private fun RoundButton(
    icon: ImageVector, label: String, size: Dp, modifier: Modifier = Modifier,
    filled: Boolean = false, enabled: Boolean = true, onClick: () -> Unit,
) {
    var focused by remember { mutableStateOf(false) }
    val scale by animateFloatAsState(if (focused) 1.12f else 1f, label = "musicButton")
    Box(
        modifier.size(size).graphicsLayer { scaleX = scale; scaleY = scale }
            .onFocusChanged { focused = it.isFocused }
            .clip(CircleShape)
            .background(if (filled) Color.White else Color.White.copy(alpha = if (focused) 0.24f else 0.12f))
            .clickable(enabled = enabled, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        val tint = if (filled) Color.Black else Color.White.copy(alpha = if (enabled) 1f else 0.35f)
        Icon(icon, label, tint = tint, modifier = Modifier.size(size * 0.5f))
    }
}

/** What plays next: the rest of the queue, then the recommendations that would follow it. */
@Composable
private fun UpNext(state: PlayerState, manager: PlayerManager, onPicked: () -> Unit, modifier: Modifier) {
    val queued = state.queue.withIndex().filter { it.index > state.queueIndex }
    val related = state.details?.related.orEmpty().filterIsInstance<VideoItem>()
        .filter { v -> !v.isShort && !v.isLive && state.queue.none { it.id == v.id } }
    Column(modifier) {
        Text("Up next", color = Color.White, style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(start = 8.dp, bottom = 8.dp))
        if (queued.isEmpty() && related.isEmpty()) {
            Text(
                if (state.details == null) "Loading…" else "Nothing more to play.",
                color = Color.White.copy(alpha = 0.6f), fontSize = 14.sp, modifier = Modifier.padding(8.dp),
            )
        }
        LazyColumn(contentPadding = PaddingValues(bottom = 8.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            items(queued, key = { "q:${it.index}:${it.value.id}" }) { (i, v) -> UpNextRow(v) { onPicked(); manager.playQueueIndex(i) } }
            items(related, key = { "r:${it.id}" }) { v ->
                // Queued after the current song, so Previous comes back to it.
                UpNextRow(v) { onPicked(); manager.addToQueue(v, next = true); manager.next() }
            }
        }
    }
}

@Composable
private fun UpNextRow(v: VideoItem, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).clickable(onClick = onClick).padding(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box {
            Cover(v.id, Modifier.size(56.dp).clip(RoundedCornerShape(6.dp)))
        }
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(v.title, color = Color.White, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis, lineHeight = 18.sp)
            Text(
                listOfNotNull(v.channelName.takeIf { it.isNotBlank() }, v.durationSec.takeIf { it > 0 }?.let { Format.duration(it) }).joinToString(" • "),
                color = Color.White.copy(alpha = 0.6f), fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
        }
    }
}
