package com.streamtube.app.ui.components

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import com.streamtube.app.data.account.AccountRepository
import com.streamtube.app.ui.LocalAccount
import com.streamtube.app.ui.LocalActions
import com.streamtube.app.ui.LocalContainer
import com.streamtube.app.ui.describe
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

internal class AccountWatchLaterAction(val state: WatchLaterState, val onClick: () -> Unit)

@Composable
internal fun rememberWatchLaterAction(
    videoId: String,
    repository: AccountRepository = LocalContainer.current.account,
    checkMembership: Boolean = true,
    onEdit: () -> Unit = {},
): AccountWatchLaterAction? {
    val account = LocalAccount.current ?: return null
    val scope = LocalContainer.current.scope
    val actions = LocalActions.current
    return key(account, videoId) {
        var state by remember { mutableStateOf(WatchLaterState.Checking) }
        var attempt by remember { mutableIntStateOf(0) }
        if (checkMembership) LaunchedEffect(attempt) {
            val lookup = launch {
                state = try {
                    WatchLaterState.from(repository.inWatchLater(account, videoId))
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    WatchLaterState.Retry
                }
            }
            repository.watchLaterEdit.collect { edit ->
                if (edit.account === account && edit.videoId == videoId) {
                    lookup.cancel()
                    state = WatchLaterState.from(edit.saved)
                }
            }
        }
        AccountWatchLaterAction(state) {
            if (state == WatchLaterState.Retry) {
                state = WatchLaterState.Checking
                attempt++
            } else if (state.enabled) {
                val save = state == WatchLaterState.Unsaved
                state = WatchLaterState.Updating
                scope.launch {
                    try {
                        repository.setWatchLater(account, videoId, save)
                        actions.toast(if (save) "Saved to Watch later on YouTube" else "Removed from Watch later on YouTube")
                    } catch (e: CancellationException) {
                        throw e
                    } catch (e: Exception) {
                        state = WatchLaterState.Retry
                        actions.toast(describe(e))
                    }
                }
                onEdit()
            }
        }
    }
}
