package com.streamtube.app.ui.screens.library

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.WatchLater
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.streamtube.app.data.model.PagedResult
import com.streamtube.app.data.model.VideoItem
import com.streamtube.app.ui.LocalAccount
import com.streamtube.app.ui.LocalActions
import com.streamtube.app.ui.LocalContainer
import com.streamtube.app.ui.Pager
import com.streamtube.app.ui.components.BackTopBar
import com.streamtube.app.ui.components.ErrorState
import com.streamtube.app.ui.components.RefreshBox
import com.streamtube.app.ui.components.StateMessage
import com.streamtube.app.ui.components.VideoRow
import com.streamtube.app.ui.components.VideoRowSkeleton
import org.schabi.newpipe.extractor.Page

@Composable
internal fun WatchLaterScreen(loadPage: suspend (Page?) -> PagedResult<VideoItem>) {
    val account = LocalAccount.current
    Column(Modifier.fillMaxSize()) {
        BackTopBar(title = "Watch later", subtitle = account?.let { "YouTube · ${it.name}" })
        if (account == null) {
            StateMessage(
                icon = Icons.Outlined.WatchLater, title = "Sign in to see Watch later on YouTube",
                actionLabel = "Sign in", onAction = LocalActions.current::openAccount,
            )
        } else key(account) {
            val scope = rememberCoroutineScope()
            val pager = remember {
                Pager(scope, first = { loadPage(null) }, more = { loadPage(it) }, dedupeKey = { it.id })
            }
            LaunchedEffect(pager) { pager.load() }
            val state by pager.state.collectAsStateWithLifecycle()
            val progress by LocalContainer.current.library.progress.collectAsStateWithLifecycle(emptyMap())
            val refresh = { pager.load(refresh = true) }
            RefreshBox(refreshing = state.refreshing, onRefresh = refresh, topInset = 0.dp) {
                LazyColumn(modifier = Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
                    val error = state.error
                    val moreError = state.moreError
                    when {
                        error != null -> item { ErrorState(message = error, onRetry = refresh) }
                        !state.loaded -> items(6) { VideoRowSkeleton() }
                        state.items.isEmpty() && state.endReached -> item {
                            StateMessage(
                                icon = Icons.Outlined.WatchLater, title = "No videos yet",
                                message = "Videos you save to Watch later on YouTube will appear here.",
                            )
                        }
                    }
                    items(items = state.items, key = { it.id }) { video ->
                        VideoRow(
                            video = video, progress = progress[video.id] ?: 0f,
                            queue = state.items, queueTitle = "Watch later",
                        )
                    }
                    if (moreError != null) item { ErrorState(message = moreError, onRetry = pager::retryMore) }
                    else if (state.loaded && !state.endReached && !state.refreshing && error == null) item {
                        LaunchedEffect(state.items.size) { pager.loadMore() }
                        VideoRowSkeleton()
                    }
                }
            }
        }
    }
}
