package com.streamtube.app.ui.screens.watch

import com.streamtube.app.R as AppR
import com.streamtube.app.appText

import android.content.res.Configuration
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.outlined.VolumeUp
import androidx.compose.material.icons.filled.Check
import androidx.compose.material.icons.outlined.Bedtime
import androidx.compose.material.icons.outlined.ClosedCaption
import androidx.compose.material.icons.outlined.Headphones
import androidx.compose.material.icons.outlined.Info
import androidx.compose.material.icons.outlined.Loop
import androidx.compose.material.icons.outlined.Speed
import androidx.compose.material.icons.outlined.Tune
import androidx.compose.material.icons.outlined.AspectRatio
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.scale
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.unit.dp
import com.streamtube.app.player.PlayerManager
import com.streamtube.app.player.PlayerState
import com.streamtube.app.util.Format
import com.streamtube.app.util.speed

private enum class Page { Main, Quality, Speed, Captions, Audio, Sleep }

/** The player's gear menu: quality, speed, captions, audio track, loop, sleep timer... */
@Composable
fun PlayerSettingsSheet(
    manager: PlayerManager,
    state: PlayerState,
    zoom: Boolean,
    onZoom: (Boolean) -> Unit,
    showStats: Boolean,
    onStats: (Boolean) -> Unit,
    onDismiss: () -> Unit,
) {
    var page by remember { mutableStateOf(Page.Main) }
    val cfg = LocalConfiguration.current
    val isLandscape = cfg.screenWidthDp > cfg.screenHeightDp
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        sheetMaxWidth = if (isLandscape) 340.dp else BottomSheetDefaults.SheetMaxWidth,
        dragHandle = if (isLandscape) null else { { BottomSheetDefaults.DragHandle() } },
    ) {
        AnimatedContent(
            page,
            transitionSpec = {
                if (targetState != Page.Main) (slideInHorizontally { it / 3 } + fadeIn()) togetherWith (slideOutHorizontally { -it / 3 } + fadeOut())
                else (slideInHorizontally { -it / 3 } + fadeIn()) togetherWith (slideOutHorizontally { it / 3 } + fadeOut())
            },
            label = "playerSettings",
        ) { p ->
            Column(Modifier.fillMaxWidth().heightIn(max = if (isLandscape) 220.dp else 560.dp).verticalScroll(rememberScrollState()).navigationBarsPadding().padding(top = if (isLandscape) 6.dp else 0.dp, bottom = if (isLandscape) 6.dp else 12.dp)) {
                when (p) {
                    Page.Main -> {
                        val qualityLabel = when {
                            state.audioOnly -> appText(AppR.string.ui_audio_only)
                            state.selectedQuality == 0 -> appText(AppR.string.ui_auto) + (state.playingQuality.takeIf { it > 0 }?.let { " (${it}p)" } ?: "")
                            else -> "${state.selectedQuality}p"
                        }
                        if (!state.audioOnly && state.qualities.isNotEmpty()) MenuRow(Icons.Outlined.Tune, appText(AppR.string.ui_quality), qualityLabel, isLandscape) { page = Page.Quality }
                        if (state.current?.isLive != true) MenuRow(Icons.Outlined.Speed, appText(AppR.string.ui_playback_speed), if (state.speed == 1f) "Normal" else Format.speed(state.speed), isLandscape) { page = Page.Speed }
                        MenuRow(Icons.Outlined.ClosedCaption, appText(AppR.string.ui_captions), state.captions.firstOrNull { it.id == state.selectedCaption }?.label ?: if (state.captions.isEmpty()) appText(AppR.string.ui_unavailable) else appText(AppR.string.ui_off), isLandscape) {
                            if (state.captions.isNotEmpty()) page = Page.Captions
                        }
                        if (state.audioTracks.size > 1) MenuRow(Icons.AutoMirrored.Outlined.VolumeUp, appText(AppR.string.ui_audio_track), state.audioTracks.firstOrNull { it.id == state.selectedAudio }?.label ?: appText(AppR.string.ui_default), isLandscape) { page = Page.Audio }
                        ToggleRow(Icons.Outlined.Loop, appText(AppR.string.ui_loop_video), state.loop, isLandscape) { manager.setLoop(it) }
                        if (state.current?.isLive != true) ToggleRow(Icons.Outlined.Headphones, appText(AppR.string.ui_audio_only), state.audioOnly, isLandscape) { manager.setAudioOnly(it); onDismiss() }
                        ToggleRow(Icons.Outlined.AspectRatio, appText(AppR.string.ui_zoom_to_fill), zoom, isLandscape) { onZoom(it) }
                        MenuRow(Icons.Outlined.Bedtime, appText(AppR.string.ui_sleep_timer), when {
                            state.sleepAtEnd -> appText(AppR.string.ui_end_of_video)
                            state.sleepAt > 0 -> appText(AppR.string.ui_1_min_left, ((state.sleepAt - System.currentTimeMillis()) / 60_000 + 1))
                            else -> appText(AppR.string.ui_off)
                        }, isLandscape) { page = Page.Sleep }
                        ToggleRow(Icons.Outlined.Info, appText(AppR.string.ui_stats_for_nerds), showStats, isLandscape) { onStats(it); onDismiss() }
                    }
                    Page.Quality -> {
                        Header(appText(AppR.string.ui_quality), isLandscape) { page = Page.Main }
                        Choice(appText(AppR.string.ui_auto), appText(AppR.string.ui_adjusts_to_your_connection), state.selectedQuality == 0, isLandscape) { manager.applyQuality(0); onDismiss() }
                        state.qualities.forEach { q ->
                            Choice(q.label, if (q.height >= 2160) "4K" else if (q.height >= 1440) "HD" else if (q.height >= 720) "HD" else null, state.selectedQuality == q.height, isLandscape) {
                                manager.applyQuality(q.height); onDismiss()
                            }
                        }
                    }
                    Page.Speed -> {
                        Header(appText(AppR.string.ui_playback_speed), isLandscape) { page = Page.Main }
                        var custom by remember { mutableFloatStateOf(state.speed) }
                        Column(Modifier.padding(horizontal = 24.dp, vertical = 8.dp)) {
                            Text(Format.speed(custom), style = MaterialTheme.typography.headlineSmall, modifier = Modifier.align(Alignment.CenterHorizontally))
                            Slider(value = custom, onValueChange = { custom = (Math.round(it * 20) / 20f) }, valueRange = 0.25f..4f, onValueChangeFinished = { manager.setSpeed(custom) })
                        }
                        listOf(0.25f, 0.5f, 0.75f, 1f, 1.25f, 1.5f, 1.75f, 2f, 3f).forEach { s ->
                            Choice(if (s == 1f) "Normal" else Format.speed(s), null, state.speed == s, isLandscape) { manager.setSpeed(s); onDismiss() }
                        }
                    }
                    Page.Captions -> {
                        Header(appText(AppR.string.ui_captions), isLandscape) { page = Page.Main }
                        Choice(appText(AppR.string.ui_off), null, state.selectedCaption == null, isLandscape) { manager.selectCaption(null); onDismiss() }
                        state.captions.forEach { c -> Choice(c.label, null, state.selectedCaption == c.id, isLandscape) { manager.selectCaption(c.id); onDismiss() } }
                    }
                    Page.Audio -> {
                        Header(appText(AppR.string.ui_audio_track), isLandscape) { page = Page.Main }
                        state.audioTracks.forEach { a -> Choice(a.label, null, state.selectedAudio == a.id, isLandscape) { manager.selectAudio(a.id); onDismiss() } }
                    }
                    Page.Sleep -> {
                        Header(appText(AppR.string.ui_sleep_timer), isLandscape) { page = Page.Main }
                        Choice(appText(AppR.string.ui_off), null, state.sleepAt == 0L && !state.sleepAtEnd, isLandscape) { manager.setSleepTimer(0); onDismiss() }
                        listOf(10, 15, 20, 30, 45, 60).forEach { m -> Choice(appText(AppR.string.ui_1_minutes, m), null, false, isLandscape) { manager.setSleepTimer(m); onDismiss() } }
                        Choice(appText(AppR.string.ui_end_of_video), null, state.sleepAtEnd, isLandscape) { manager.setSleepTimer(-1); onDismiss() }
                    }
                }
            }
        }
    }
}

@Composable
private fun Header(title: String, compact: Boolean = false, onBack: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClick = onBack).padding(horizontal = 16.dp, vertical = if (compact) 8.dp else 14.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(Icons.AutoMirrored.Filled.ArrowBack, appText(AppR.string.ui_back))
        Spacer(Modifier.width(20.dp))
        Text(title, style = MaterialTheme.typography.titleMedium)
    }
}

@Composable
private fun MenuRow(icon: ImageVector, title: String, value: String, compact: Boolean = false, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 20.dp, vertical = if (compact) 8.dp else 14.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(icon, null)
        Spacer(Modifier.width(20.dp))
        Text(title, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
        Text(value, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1)
        Icon(Icons.Rounded.ChevronRight, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun ToggleRow(icon: ImageVector, title: String, checked: Boolean, compact: Boolean = false, onChange: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().clickable { onChange(!checked) }.padding(horizontal = 20.dp, vertical = if (compact) 2.dp else 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(icon, null)
        Spacer(Modifier.width(20.dp))
        Text(title, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
        Switch(checked = checked, onCheckedChange = onChange, modifier = if (compact) Modifier.scale(0.8f) else Modifier)
    }
}

@Composable
private fun Choice(title: String, badge: String?, selected: Boolean, compact: Boolean = false, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 20.dp, vertical = if (compact) 8.dp else 14.dp), verticalAlignment = Alignment.CenterVertically) {
        Icon(Icons.Filled.Check, null, Modifier.size(22.dp), tint = if (selected) MaterialTheme.colorScheme.primary else androidx.compose.ui.graphics.Color.Transparent)
        Spacer(Modifier.width(20.dp))
        Text(title, style = MaterialTheme.typography.bodyLarge)
        if (badge != null) {
            Spacer(Modifier.width(6.dp))
            Text(badge, style = MaterialTheme.typography.labelSmall, color = MaterialTheme.colorScheme.primary)
        }
    }
}
