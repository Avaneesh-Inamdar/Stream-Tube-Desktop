package com.streamtube.app.ui.screens.music

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import com.streamtube.app.AppContainer
import com.streamtube.app.data.ContentFilter
import com.streamtube.app.data.Kiosk
import com.streamtube.app.data.SearchFilter
import com.streamtube.app.data.model.ContentItem
import com.streamtube.app.data.model.VideoItem
import com.streamtube.app.ui.AppActions
import com.streamtube.app.ui.LocalActions
import com.streamtube.app.ui.LocalContainer
import com.streamtube.app.ui.MusicRoute
import com.streamtube.app.ui.OnTabReselect
import com.streamtube.app.ui.Pager
import com.streamtube.app.ui.components.ChipRow
import com.streamtube.app.ui.components.HideOnScrollScaffold
import com.streamtube.app.ui.components.MainTopBar
import com.streamtube.app.ui.screens.home.FeedGrid
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn

/** One Music chip: YouTube's music chart, or songs for a mood. */
data class MusicShelf(val label: String, val query: String?)

class MusicViewModel(private val c: AppContainer) : ViewModel() {
    val shelves = listOf(
        MusicShelf("Top music", null),
        MusicShelf("Chill", "chill songs"),
        MusicShelf("Party", "party songs"),
        MusicShelf("Workout", "workout songs"),
        MusicShelf("Focus", "focus music"),
        MusicShelf("Romance", "romantic songs"),
        MusicShelf("Sleep", "sleep music"),
    )

    private val pagers = HashMap<MusicShelf, Pager<ContentItem>>()
    val gridStates = HashMap<MusicShelf, LazyGridState>()

    val filter = combine(c.settings.settings, c.library.blocked) { s, blocked ->
        ContentFilter(s, blocked.map { it.url }.toSet(), emptySet())
    }.stateIn(viewModelScope, SharingStarted.Eagerly, null)

    val progress = c.library.progress.stateIn(viewModelScope, SharingStarted.Eagerly, emptyMap())

    fun pager(shelf: MusicShelf): Pager<ContentItem> = pagers.getOrPut(shelf) {
        val query = shelf.query
        var usingSearch = query != null
        Pager(
            viewModelScope,
            first = {
                val chart = if (query == null) runCatching { c.youtube.kiosk(Kiosk.Music) }.getOrNull() else null
                if (chart != null && chart.items.isNotEmpty()) chart else {
                    usingSearch = true
                    c.youtube.search(query ?: "top songs", SearchFilter.Music)
                }
            },
            more = { page ->
                if (usingSearch) c.youtube.searchMore(query ?: "top songs", SearchFilter.Music, page)
                else c.youtube.kioskMore(Kiosk.Music, page)
            },
            dedupeKey = { it.key },
        )
    }
}

/**
 * TV's Music page, from the side menu: the music chart and moods. A song opens in Music mode
 * (cover, controls and up next) with the rest of the list queued after it.
 */
@Composable
fun MusicScreen() {
    val c = LocalContainer.current
    val vm: MusicViewModel = viewModel { MusicViewModel(c) }
    var selected by rememberSaveable { mutableIntStateOf(0) }
    val shelf = vm.shelves[selected.coerceIn(0, vm.shelves.lastIndex)]
    OnTabReselect(MusicRoute) {
        val g = vm.gridStates[shelf]
        if (g == null || g.firstVisibleItemIndex == 0) vm.pager(shelf).load(refresh = true) else g.scrollToItem(0)
    }

    HideOnScrollScaffold(header = {
        Column {
            MainTopBar()
            ChipRow(vm.shelves.map { it.label }, selected, { selected = it }, Modifier.padding(bottom = 8.dp))
        }
    }) { padding ->
        AnimatedContent(
            targetState = shelf,
            transitionSpec = { fadeIn(tween(220, delayMillis = 60)) togetherWith fadeOut(tween(100)) },
            label = "musicShelf",
        ) { s ->
            val pager = vm.pager(s)
            LaunchedEffect(s) { pager.load() }
            val state by pager.state.collectAsState()
            val filter by vm.filter.collectAsState()
            val progress by vm.progress.collectAsState()
            val songs by rememberUpdatedState(state.items.filterIsInstance<VideoItem>().filter { !it.isShort && !it.isLive })
            val actions = LocalActions.current
            val musicActions = remember(actions, s) {
                object : AppActions by actions {
                    override fun playVideo(video: VideoItem, queue: List<VideoItem>?, queueTitle: String?, startMs: Long?) =
                        actions.playMusic(video, queue ?: songs, queueTitle ?: s.label)
                }
            }
            CompositionLocalProvider(LocalActions provides musicActions) {
                FeedGrid(
                    gridState = vm.gridStates.getOrPut(s) { LazyGridState() },
                    state = state,
                    filter = filter,
                    progress = progress,
                    padding = padding,
                    onRefresh = { pager.load(refresh = true) },
                    onMore = { pager.loadMore() },
                    onRetryMore = { pager.retryMore() },
                    emptyTitle = "No music here",
                    emptyMessage = "Try another chip, or refresh.",
                    shelfShorts = false,
                )
            }
        }
    }
}
