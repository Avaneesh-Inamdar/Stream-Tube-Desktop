package com.streamtube.app.ui

import androidx.compose.runtime.Immutable
import com.streamtube.app.data.model.PagedResult
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import org.schabi.newpipe.extractor.Page

@Immutable
data class ListState<T>(
    val items: List<T> = emptyList(),
    val loading: Boolean = false,
    val refreshing: Boolean = false,
    val loadingMore: Boolean = false,
    val failure: Exception? = null,
    val moreFailure: Exception? = null,
    val endReached: Boolean = false,
    val pageCount: Int = 0,
) {
    val loaded get() = pageCount > 0
    val error = failure?.let(::describe)
    val moreError = moreFailure?.let(::describe)
}

/** First page, more pages and pull-to-refresh for one list from NewPipe. */
class Pager<T>(
    private val scope: CoroutineScope,
    private val first: suspend () -> PagedResult<T>,
    private val more: suspend (Page) -> PagedResult<T>,
    private val dedupeKey: (T) -> Any = { it as Any },
) {
    private val _state = MutableStateFlow(ListState<T>())
    val state: StateFlow<ListState<T>> = _state.asStateFlow()
    private var next: Page? = null
    private var job: Job? = null

    fun load(refresh: Boolean = false) {
        if (!refresh && (_state.value.loaded || _state.value.loading)) return
        job?.cancel()
        _state.update { it.copy(loading = !refresh || it.items.isEmpty(), refreshing = refresh && it.items.isNotEmpty(), loadingMore = false, failure = null, moreFailure = null) }
        job = scope.launch {
            try {
                val r = first()
                next = r.nextPage
                _state.value = ListState(
                    items = r.items.distinctBy(dedupeKey), pageCount = 1,
                    endReached = r.nextPage == null || !Page.isValid(r.nextPage),
                )
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(loading = false, refreshing = false, failure = e) }
            }
        }
    }

    fun loadMore() {
        val s = _state.value
        val page = next
        if (s.loading || s.loadingMore || s.endReached || page == null || s.moreError != null) return
        _state.update { it.copy(loadingMore = true) }
        job = scope.launch {
            try {
                val r = more(page)
                next = r.nextPage
                _state.update {
                    val keys = it.items.map(dedupeKey).toHashSet()
                    it.copy(
                        items = it.items + r.items.filter { x -> keys.add(dedupeKey(x)) },
                        loadingMore = false, pageCount = it.pageCount + 1,
                        endReached = r.nextPage == null || !Page.isValid(r.nextPage),
                    )
                }
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(loadingMore = false, moreFailure = e) }
            }
        }
    }

    fun remove(key: Any) {
        _state.update { state -> state.copy(items = state.items.filterNot { dedupeKey(it) == key }) }
        if (state.value.loading || state.value.refreshing || state.value.loadingMore) load(refresh = true)
    }

    fun retryMore() {
        _state.update { it.copy(moreFailure = null) }
        loadMore()
    }
}

fun describe(e: Throwable): String {
    val name = e::class.java.simpleName
    return when {
        e is java.net.UnknownHostException || e is java.net.ConnectException -> "You're offline. Check your connection and try again."
        e is java.net.SocketTimeoutException -> "YouTube took too long to answer. Try again."
        name.contains("ReCaptcha") -> "YouTube is asking to confirm you're not a bot. Try again later or on another network."
        name.contains("ContentNotAvailable") || name.contains("NotAvailable") -> e.message ?: "This content isn't available."
        e is java.io.IOException -> "Couldn't reach YouTube. Check your connection."
        else -> e.message?.takeIf { it.length < 160 } ?: "Something went wrong."
    }
}
