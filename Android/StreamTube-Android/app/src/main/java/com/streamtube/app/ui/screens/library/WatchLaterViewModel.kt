package com.streamtube.app.ui.screens.library

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.streamtube.app.data.account.AccountInfo
import com.streamtube.app.data.account.AccountRepository
import com.streamtube.app.data.account.WatchLaterCover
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
                    var total: Long? = null
                    val pager = Pager(
                        scope = this,
                        first = { repository.watchLater(account).also { total = it.totalCount } },
                        more = { token -> repository.watchLater(account, token).also { total = total ?: it.totalCount } },
                        dedupeKey = { it.id },
                    )
                    launch {
                        pager.state.collect { state ->
                            if (!state.loaded || state.loading || state.refreshing || state.error != null) return@collect
                            val count = total ?: if (state.endReached) state.items.size.toLong() else -1L
                            val first = state.items.firstOrNull()
                            repository.updateWatchLaterCover(account) {
                                if (first == null || first.thumbnail.isBlank()) WatchLaterCover.countOnly(count)
                                else WatchLaterCover(first.id, first.thumbnail, count)
                            }
                        }
                    }
                    playlist.value = account to pager
                    pager.load()
                    repository.watchLaterEdit.collect { edit ->
                        if (edit.account === account) {
                            if (edit.saved) pager.load(refresh = true)
                            else {
                                total = total?.minus(1)?.coerceAtLeast(-1L)
                                pager.remove(edit.videoId)
                            }
                        }
                    }
                }
            }
        }
    }
}
