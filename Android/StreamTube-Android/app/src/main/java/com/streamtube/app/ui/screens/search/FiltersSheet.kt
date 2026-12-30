package com.streamtube.app.ui.screens.search

import com.streamtube.app.R as AppR
import com.streamtube.app.appText

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.streamtube.app.data.innertube.SearchFilters
import com.streamtube.app.ui.components.Chip

private val SORTS get() = listOf(appText(AppR.string.ui_relevance), appText(AppR.string.ui_rating), appText(AppR.string.ui_upload_date), appText(AppR.string.ui_view_count))
private val DATES get() = listOf(appText(AppR.string.ui_any_time), appText(AppR.string.ui_last_hour), appText(AppR.string.ui_today), appText(AppR.string.ui_this_week), appText(AppR.string.ui_this_month), appText(AppR.string.ui_this_year))
private val TYPES get() = listOf(appText(AppR.string.ui_all), appText(AppR.string.ui_video), appText(AppR.string.ui_channel), "Playlist", appText(AppR.string.ui_movie))
private val DURATIONS get() = listOf(appText(AppR.string.ui_any), appText(AppR.string.ui_under_4_minutes), appText(AppR.string.ui_4_20_minutes), appText(AppR.string.ui_over_20_minutes))
/** The duration chips in reading order, and the value YouTube uses for each. */
private val DURATION_VALUES = listOf(0, 1, 3, 2)

/** YouTube's "Search filters" sheet. */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun FiltersSheet(current: SearchFilters, onDismiss: () -> Unit, onApply: (SearchFilters) -> Unit) {
    var f by remember { mutableStateOf(current) }
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).navigationBarsPadding().padding(horizontal = 20.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(appText(AppR.string.ui_search_filters), style = MaterialTheme.typography.titleLarge, modifier = Modifier.weight(1f))
                TextButton(onClick = { f = SearchFilters() }, enabled = !f.isDefault) { Text(appText(AppR.string.ui_reset)) }
            }
            Section(appText(AppR.string.ui_sort_by)) { SORTS.forEachIndexed { i, l -> Chip(l, f.sort == i) { f = f.copy(sort = i) } } }
            Section(appText(AppR.string.ui_upload_date)) { DATES.forEachIndexed { i, l -> Chip(l, f.date == i) { f = f.copy(date = i) } } }
            Section(appText(AppR.string.ui_type)) { TYPES.forEachIndexed { i, l -> Chip(l, f.type == i) { f = f.copy(type = i) } } }
            Section(appText(AppR.string.ui_duration)) { DURATIONS.forEachIndexed { i, l -> val v = DURATION_VALUES[i]; Chip(l, f.duration == v) { f = f.copy(duration = v) } } }
            Section(appText(AppR.string.ui_features)) {
                Chip(appText(AppR.string.ui_live), f.live) { f = f.copy(live = !f.live) }
                Chip("4K", f.fourK) { f = f.copy(fourK = !f.fourK) }
                Chip("HD", f.hd) { f = f.copy(hd = !f.hd) }
                Chip(appText(AppR.string.ui_subtitles_cc), f.subtitles) { f = f.copy(subtitles = !f.subtitles) }
                Chip("Creative Commons", f.creativeCommons) { f = f.copy(creativeCommons = !f.creativeCommons) }
                Chip("HDR", f.hdr) { f = f.copy(hdr = !f.hdr) }
            }
            Spacer(Modifier.height(20.dp))
            Button(onClick = { onApply(f) }, modifier = Modifier.fillMaxWidth().height(48.dp)) { Text(appText(AppR.string.ui_apply)) }
            Spacer(Modifier.height(16.dp))
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Section(title: String, content: @Composable () -> Unit) {
    Text(title, style = MaterialTheme.typography.titleSmall, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(top = 16.dp, bottom = 8.dp))
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) { content() }
}
