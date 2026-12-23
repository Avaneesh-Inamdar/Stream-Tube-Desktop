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
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.streamtube.app.R
import com.streamtube.app.data.account.AccountRepository
import com.streamtube.app.data.account.WatchLaterSignInRequired
import com.streamtube.app.ui.LocalActions
import com.streamtube.app.ui.LocalContainer
import com.streamtube.app.ui.components.BackTopBar
import com.streamtube.app.ui.components.RefreshBox
import com.streamtube.app.ui.components.StateMessage
import com.streamtube.app.ui.components.VideoRow
import com.streamtube.app.ui.components.VideoRowSkeleton

@Composable
internal fun WatchLaterScreen(repository: AccountRepository = LocalContainer.current.account) {
    val vm: WatchLaterViewModel = viewModel { WatchLaterViewModel(repository) }
    val playlist by vm.playlist.collectAsStateWithLifecycle()
    val account = playlist?.first
    val pager = playlist?.second
    Column(modifier = Modifier.fillMaxSize()) {
        val title = stringResource(R.string.watch_later)
        BackTopBar(title = title, subtitle = if (account != null) "YouTube · ${account.name}" else null)
        if (pager == null) {
            WatchLaterSignIn()
        } else key(account) {
            val state by pager.state.collectAsStateWithLifecycle()
            val progress by LocalContainer.current.library.progress.collectAsStateWithLifecycle(emptyMap())
            val refresh = { pager.load(refresh = true) }
            RefreshBox(refreshing = state.refreshing, onRefresh = refresh, topInset = 0.dp) {
                LazyColumn(modifier = Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
                    val error = state.failure
                    val moreError = state.moreFailure
                    when {
                        error != null -> item { WatchLaterError(error = error, onRetry = refresh) }
                        !state.loaded || state.loading -> items(6) { VideoRowSkeleton() }
                        state.items.isEmpty() && state.endReached -> item {
                            StateMessage(
                                icon = Icons.Outlined.WatchLater, title = stringResource(R.string.playlist_empty),
                                message = stringResource(R.string.watch_later_empty),
                            )
                        }
                    }
                    items(items = state.items, key = { it.id }) { video ->
                        VideoRow(
                            video = video, progress = progress[video.id] ?: video.accountProgress,
                            queue = state.items, queueTitle = title,
                        )
                    }
                    if (moreError != null) item { WatchLaterError(error = moreError, onRetry = pager::retryMore) }
                    else if (state.loaded && !state.endReached && !state.refreshing && error == null) item {
                        LaunchedEffect(state.pageCount) { pager.loadMore() }
                        VideoRowSkeleton()
                    }
                }
            }
        }
    }
}

@Composable
private fun WatchLaterSignIn() {
    StateMessage(
        icon = Icons.Outlined.WatchLater, title = stringResource(R.string.watch_later_sign_in),
        actionLabel = stringResource(R.string.settings_sign_in), onAction = LocalActions.current::openAccount,
    )
}

@Composable
private fun WatchLaterError(error: Exception, onRetry: () -> Unit) {
    if (error is WatchLaterSignInRequired) WatchLaterSignIn()
    else StateMessage(
        icon = Icons.Outlined.WatchLater, title = stringResource(R.string.watch_later_load_failed),
        actionLabel = stringResource(R.string.action_retry), onAction = onRetry,
    )
}
