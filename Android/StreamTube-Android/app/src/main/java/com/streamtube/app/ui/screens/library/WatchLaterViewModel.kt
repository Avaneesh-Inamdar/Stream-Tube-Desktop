package com.streamtube.app.ui.screens.library

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.streamtube.app.data.account.AccountInfo
import com.streamtube.app.data.account.AccountRepository
import com.streamtube.app.data.model.VideoItem
import com.streamtube.app.ui.Pager
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.launch

internal class WatchLaterViewModel(repository: AccountRepository) : ViewModel() {
    val playlist = MutableStateFlow<Pair<AccountInfo, Pager<VideoItem>>?>(null)

    init {
        viewModelScope.launch {
            repository.account.distinctUntilChanged().onEach { playlist.value = null }.collectLatest { account ->
                if (account == null) return@collectLatest
                coroutineScope {
                    val pager = Pager(
                        scope = this,
                        first = { repository.watchLater(account) },
                        more = { token -> repository.watchLater(account, token) },
                        dedupeKey = { it.id },
                    )
                    playlist.value = account to pager
                    pager.load()
                    repository.watchLaterEdit.collect { edit ->
                        if (edit.account === account) {
                            if (edit.saved) pager.load(refresh = true)
                            else pager.remove(edit.videoId)
                        }
                    }
                }
            }
        }
    }
}
