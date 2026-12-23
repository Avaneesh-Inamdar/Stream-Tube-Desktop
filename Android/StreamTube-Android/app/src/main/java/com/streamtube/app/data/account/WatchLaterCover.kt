package com.streamtube.app.data.account

import com.streamtube.app.data.model.VideoItem
import kotlinx.serialization.Serializable
import kotlinx.serialization.Transient

@Serializable
internal data class WatchLaterCover(
    val videoId: String? = null,
    val thumbnail: String? = null,
    val count: Long,
    @Transient val previous: WatchLaterCover? = null,
) {
    companion object {
        fun countOnly(count: Long) = if (count >= 0) WatchLaterCover(count = count) else null
    }
}

internal fun WatchLaterCover?.afterEdit(id: String, saved: Boolean): WatchLaterCover? {
    if (saved) return WatchLaterCover(
        videoId = id,
        thumbnail = VideoItem.thumbnailFor(id),
        count = if (this != null && count >= 0) count + 1 else -1L,
        previous = if (this?.videoId != null) copy(previous = null) else null,
    )
    if (this == null) return null
    val remaining = if (count < 0) -1L else count - 1
    if (videoId == null || remaining == 0L) return WatchLaterCover.countOnly(remaining)
    val fallback = previous?.takeUnless { it.videoId == id }
    if (videoId != id) return copy(count = remaining, previous = fallback)
    return fallback?.copy(count = remaining) ?: WatchLaterCover.countOnly(remaining)
}
