package com.streamtube.app.ui

import com.streamtube.app.R as AppR
import com.streamtube.app.appText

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
    val error: String? = null,
    val moreError: String? = null,
    val endReached: Boolean = false,
    val loaded: Boolean = false,
)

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
        _state.update { it.copy(loading = !refresh || it.items.isEmpty(), refreshing = refresh && it.items.isNotEmpty(), error = null, moreError = null) }
        job = scope.launch {
            try {
                val r = first()
                next = r.nextPage
                _state.value = ListState(
                    items = r.items.distinctBy(dedupeKey), loaded = true,
                    endReached = r.nextPage == null || !Page.isValid(r.nextPage),
                )
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(loading = false, refreshing = false, error = describe(e)) }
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
                        loadingMore = false,
                        endReached = r.nextPage == null || !Page.isValid(r.nextPage),
                    )
                }
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(loadingMore = false, moreError = describe(e)) }
            }
        }
    }

    fun retryMore() {
        _state.update { it.copy(moreError = null) }
        loadMore()
    }
}

/** YouTube's own words out of the extractor's `Got error UNPLAYABLE: "This video is not available"`. */
fun youTubeReason(message: String): String =
    Regex("^Got error \\w+: \"(.*)\"$", RegexOption.DOT_MATCHES_ALL).find(message)?.groupValues?.get(1) ?: message

fun describe(e: Throwable): String {
    val name = e::class.java.simpleName
    return when {
        e is java.net.UnknownHostException || e is java.net.ConnectException -> appText(AppR.string.ui_you_re_offline_check_your_connection_and_try)
        e is java.net.SocketTimeoutException -> appText(AppR.string.ui_youtube_took_too_long_to_answer_try_again)
        name.contains("ReCaptcha") -> appText(AppR.string.ui_youtube_is_asking_to_confirm_you_re_not)
        name.contains("ContentNotAvailable") || name.contains("NotAvailable") -> youTubeReason(e.message.orEmpty()).ifBlank { appText(AppR.string.ui_this_content_isn_t_available) }
        e is java.io.IOException -> appText(AppR.string.ui_couldn_t_reach_youtube_check_your_connection)
        else -> e.message?.takeIf { it.length < 160 } ?: appText(AppR.string.ui_something_went_wrong)
    }
}
