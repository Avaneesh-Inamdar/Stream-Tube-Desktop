package com.streamtube.app.ui.screens.library

import com.streamtube.app.R as AppR
import com.streamtube.app.appText

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.expandVertically
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.Delete
import androidx.compose.material.icons.outlined.DeleteSweep
import androidx.compose.material.icons.outlined.History
import androidx.compose.material.icons.outlined.Pause
import androidx.compose.material.icons.outlined.PlayArrow
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SwipeToDismissBox
import androidx.compose.material3.SwipeToDismissBoxValue
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberSwipeToDismissBoxState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.streamtube.app.data.db.HistoryEntry
import com.streamtube.app.data.prefs.K
import com.streamtube.app.ui.LocalActions
import com.streamtube.app.ui.LocalContainer
import com.streamtube.app.ui.LocalSettings
import com.streamtube.app.ui.components.BackTopBar
import com.streamtube.app.ui.components.StateMessage
import com.streamtube.app.ui.components.VideoRow
import com.streamtube.app.ui.theme.StreamTubeTheme
import kotlinx.coroutines.launch
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit

/** Day headings like YouTube's history: Today, Yesterday, weekday, then dates. */
internal fun dayLabel(epochMs: Long, today: LocalDate = LocalDate.now()): String {
    val day = Instant.ofEpochMilli(epochMs).atZone(ZoneId.systemDefault()).toLocalDate()
    val diff = ChronoUnit.DAYS.between(day, today)
    return when {
        diff <= 0L -> appText(AppR.string.ui_today)
        diff == 1L -> appText(AppR.string.ui_yesterday)
        diff < 7L -> day.format(DateTimeFormatter.ofPattern("EEEE"))
        day.year == today.year -> day.format(DateTimeFormatter.ofPattern("MMM d"))
        else -> day.format(DateTimeFormatter.ofPattern("MMM d, yyyy"))
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HistoryScreen() {
    val c = LocalContainer.current
    val actions = LocalActions.current
    val settings = LocalSettings.current
    val history by c.library.history.collectAsState(null)
    val progress by c.library.progress.collectAsState(emptyMap())
    var query by rememberSaveable { mutableStateOf("") }
    var searching by rememberSaveable { mutableStateOf(false) }
    var menu by remember { mutableStateOf(false) }
    var confirmClear by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()

    Column(Modifier.fillMaxSize()) {
        BackTopBar(appText(AppR.string.ui_history)) {
            IconButton(onClick = { searching = !searching; if (!searching) query = "" }) { Icon(if (searching) Icons.Outlined.Close else Icons.Outlined.Search, appText(AppR.string.ui_search_history)) }
            Box {
                IconButton(onClick = { menu = true }) { Icon(Icons.Outlined.DeleteSweep, appText(AppR.string.ui_history_options)) }
                DropdownMenu(menu, { menu = false }) {
                    DropdownMenuItem(
                        text = { Text(appText(AppR.string.ui_clear_all_watch_history)) },
                        leadingIcon = { Icon(Icons.Outlined.Delete, null) },
                        onClick = { menu = false; confirmClear = true },
                    )
                    DropdownMenuItem(
                        text = { Text(if (settings.saveWatchHistory) appText(AppR.string.ui_pause_watch_history) else appText(AppR.string.ui_turn_on_watch_history)) },
                        leadingIcon = { Icon(if (settings.saveWatchHistory) Icons.Outlined.Pause else Icons.Outlined.PlayArrow, null) },
                        onClick = {
                            menu = false
                            scope.launch { c.settings.set(K.saveWatchHistory, !settings.saveWatchHistory) }
                        },
                    )
                }
            }
        }
        AnimatedVisibility(searching, enter = expandVertically() + fadeIn(), exit = shrinkVertically() + fadeOut()) {
            Row(
                Modifier.padding(horizontal = 12.dp, vertical = 4.dp).fillMaxWidth().background(StreamTubeTheme.extra.chip, RoundedCornerShape(20.dp)).padding(horizontal = 16.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Icons.Outlined.Search, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.width(10.dp))
                Box(Modifier.weight(1f)) {
                    if (query.isEmpty()) Text(appText(AppR.string.ui_search_watch_history), color = MaterialTheme.colorScheme.onSurfaceVariant)
                    BasicTextField(
                        query, { query = it }, singleLine = true,
                        textStyle = MaterialTheme.typography.bodyLarge.copy(color = MaterialTheme.colorScheme.onSurface),
                        cursorBrush = SolidColor(MaterialTheme.colorScheme.primary), modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
        }
        if (!settings.saveWatchHistory) {
            Text(
                appText(AppR.string.ui_watch_history_is_paused_videos_you_watch_won),
                style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp),
            )
        }
        val list = history
        val filtered = remember(list, query) {
            val q = query.trim().lowercase()
            list.orEmpty().filter { q.isEmpty() || it.title.lowercase().contains(q) || it.channelName.lowercase().contains(q) }
        }
        when {
            list == null -> Unit
            filtered.isEmpty() -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                StateMessage(
                    Icons.Outlined.History,
                    if (query.isNotBlank()) appText(AppR.string.ui_no_matches) else appText(AppR.string.ui_no_watch_history),
                    if (query.isNotBlank()) appText(AppR.string.ui_nothing_in_your_history_matches_1, query) else appText(AppR.string.ui_videos_you_watch_will_show_up_here),
                )
            }
            else -> {
                val groups = remember(filtered) { filtered.groupBy { dayLabel(it.watchedAt) } }
                LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
                    groups.forEach { (label, entries) ->
                        item(key = "h-$label") {
                            Text(label, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(start = 16.dp, top = 16.dp, bottom = 6.dp))
                        }
                        items(entries, key = { it.videoId }) { e ->
                            HistoryItem(e, progress[e.videoId] ?: 0f, Modifier.animateItem()) {
                                scope.launch { c.library.removeFromHistory(e.videoId) }
                                actions.toast(appText(AppR.string.ui_removed_from_watch_history), appText(AppR.string.ui_undo)) {
                                    scope.launch { c.db.history().upsert(e) }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    if (confirmClear) AlertDialog(
        onDismissRequest = { confirmClear = false },
        title = { Text(appText(AppR.string.ui_clear_watch_history)) },
        text = { Text(appText(AppR.string.ui_all_videos_you_ve_watched_and_their_resume)) },
        confirmButton = {
            TextButton(onClick = {
                confirmClear = false
                scope.launch { c.library.clearHistory() }
                actions.toast(appText(AppR.string.ui_watch_history_cleared))
            }) { Text(appText(AppR.string.ui_clear)) }
        },
        dismissButton = { TextButton(onClick = { confirmClear = false }) { Text(appText(AppR.string.ui_cancel)) } },
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun HistoryItem(e: HistoryEntry, progress: Float, modifier: Modifier, onRemove: () -> Unit) {
    val state = rememberSwipeToDismissBoxState()
    SwipeToDismissBox(
        state = state,
        modifier = modifier,
        enableDismissFromStartToEnd = false,
        onDismiss = { onRemove() },
        backgroundContent = {
            val bg by animateColorAsState(
                if (state.targetValue == SwipeToDismissBoxValue.EndToStart) MaterialTheme.colorScheme.error else Color.Transparent,
                label = "swipeBg",
            )
            Box(Modifier.fillMaxSize().background(bg).padding(horizontal = 24.dp), contentAlignment = Alignment.CenterEnd) {
                Icon(Icons.Outlined.Delete, appText(AppR.string.ui_remove), tint = MaterialTheme.colorScheme.onError)
            }
        },
    ) {
        Box(Modifier.background(MaterialTheme.colorScheme.background)) {
            VideoRow(e.toVideo(), progress = progress, fromHistory = true)
        }
    }
}
