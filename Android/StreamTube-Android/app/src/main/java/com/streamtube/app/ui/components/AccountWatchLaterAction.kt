package com.streamtube.app.ui.components

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalResources
import com.streamtube.app.R
import com.streamtube.app.data.account.AccountRepository
import com.streamtube.app.data.model.VideoItem
import com.streamtube.app.ui.LocalAccount
import com.streamtube.app.ui.LocalActions
import com.streamtube.app.ui.LocalContainer
import com.streamtube.app.ui.playlistEditMessage
import kotlinx.coroutines.launch

internal class AccountWatchLaterAction(val state: WatchLaterState, val onClick: () -> Unit)

@Composable
internal fun rememberWatchLaterAction(
    videoId: String,
    repository: AccountRepository = LocalContainer.current.account,
    checkMembership: Boolean = true,
): AccountWatchLaterAction? {
    val account = LocalAccount.current ?: return null
    val scope = LocalContainer.current.scope
    val actions = LocalActions.current
    val resources = LocalResources.current
    return key(account, videoId) {
        var state by remember { mutableStateOf(WatchLaterState.Checking) }
        var attempt by remember { mutableIntStateOf(0) }
        if (checkMembership) LaunchedEffect(attempt) {
            val lookup = launch {
                state = try {
                    WatchLaterState.from(repository.inWatchLater(account, videoId))
                } catch (e: Exception) {
                    WatchLaterState.from(e)
                }
            }
            repository.watchLaterEdit.collect { edit ->
                if (edit.account === account && edit.videoId == videoId) {
                    lookup.cancel()
                    state = WatchLaterState.from(edit.saved)
                }
            }
        }

        fun edit(save: Boolean) {
            state = WatchLaterState.Updating
            scope.launch {
                try {
                    repository.setWatchLater(account, videoId, save)
                    actions.toast(resources.playlistEditMessage(added = save, title = resources.getString(R.string.watch_later_youtube)))
                } catch (e: Exception) {
                    state = WatchLaterState.from(e)
                    if (state == WatchLaterState.SignIn) {
                        actions.toast(
                            message = resources.getString(R.string.watch_later_sign_in),
                            actionLabel = resources.getString(R.string.settings_sign_in),
                            action = actions::openAccount,
                        )
                    } else {
                        actions.toast(resources.getString(R.string.watch_later_update_failed))
                    }
                }
            }
        }

        AccountWatchLaterAction(state) {
            when (state) {
                WatchLaterState.SignIn -> actions.openAccount()
                WatchLaterState.Retry -> {
                    state = WatchLaterState.Checking
                    attempt++
                }
                WatchLaterState.Saved -> edit(save = false)
                WatchLaterState.Unsaved -> edit(save = true)
                WatchLaterState.Checking, WatchLaterState.Updating -> Unit
            }
        }
    }
}

@Composable
internal fun localWatchLaterClick(video: VideoItem): () -> Unit {
    val c = LocalContainer.current
    val actions = LocalActions.current
    val resources = LocalResources.current
    return {
        c.scope.launch {
            val added = c.library.toggleWatchLater(video)
            actions.toast(resources.playlistEditMessage(added = added, title = resources.getString(R.string.watch_later)))
        }
    }
}
