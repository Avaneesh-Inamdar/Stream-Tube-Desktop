package com.streamtube.app.ui.components

import androidx.annotation.StringRes
import com.streamtube.app.R
import com.streamtube.app.data.account.WatchLaterSignInRequired
import kotlinx.coroutines.CancellationException

internal enum class WatchLaterState(@get:StringRes val pillLabel: Int, @get:StringRes val menuLabel: Int) {
    Checking(R.string.watch_later_checking, R.string.watch_later_menu_checking),
    SignIn(R.string.settings_sign_in, R.string.watch_later_sign_in),
    Retry(R.string.action_retry, R.string.watch_later_menu_retry),
    Saved(R.string.watch_later_saved, R.string.watch_later_menu_remove),
    Unsaved(R.string.watch_later, R.string.watch_later_menu_save),
    Updating(R.string.watch_later_updating, R.string.watch_later_menu_updating);

    val enabled get() = this != Checking && this != Updating

    companion object {
        fun from(saved: Boolean) = if (saved) Saved else Unsaved

        fun from(error: Exception) = when (error) {
            is CancellationException -> throw error
            is WatchLaterSignInRequired -> SignIn
            else -> Retry
        }
    }
}
