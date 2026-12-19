package com.streamtube.app.data.innertube

import com.streamtube.app.data.innertube.J.get
import com.streamtube.app.data.model.PagedResult
import com.streamtube.app.data.model.VideoItem
import kotlinx.serialization.json.JsonElement
import org.schabi.newpipe.extractor.Page

internal fun parseWatchLater(response: JsonElement, token: String? = null): PagedResult<VideoItem> {
    val failure = "YouTube couldn't load Watch later."
    if (J.findAll(response["alerts"], "type").any { J.str(it) == "ERROR" }) error(failure)

    val contents = response["contents"]
    val playlist = J.find(contents, "playlistVideoListRenderer")
    val rows = if (token == null) playlist ?: contents else response["continuationContents"]
        ?: response["onResponseReceivedActions"] ?: response["onResponseReceivedCommands"]
    val page = Items.collect(rows ?: error(failure), onVideo = ::withWatchProgress)
    val videos = page.items.filterIsInstance<VideoItem>().filter { it.id.isNotBlank() }
    if (videos.isEmpty() && token == null && playlist == null &&
        J.find(response, "entityMetadataRenderer") == null && J.find(response, "playlistMetadataRenderer") == null
    ) error(failure)
    val next = page.continuation?.takeIf { it.isNotBlank() && it != token }
    return PagedResult(videos, if (next != null) Page(next) else null)
}

private fun withWatchProgress(video: VideoItem, renderer: JsonElement): VideoItem {
    fun at(positionMs: Long) = if (positionMs > 0) video.copy(accountPositionMs = positionMs) else video

    val duration = video.durationSec
    for (endpoint in J.findAll(renderer, "watchEndpoint")) {
        if (J.str(endpoint["videoId"]) != video.id) continue
        val seconds = J.double(endpoint["startTimeSeconds"]) ?: continue
        if (seconds.isFinite() && seconds >= 0 && (duration == 0L || seconds <= duration)) {
            return at((seconds * 1000).toLong())
        }
    }
    if (duration <= 0) return video
    fun percent(key: String, field: String) = J.double(J.find(renderer, key)[field])?.takeIf { it in 0.0..100.0 }
    val watched = percent("thumbnailOverlayResumePlaybackRenderer", "percentDurationWatched")
        ?: percent("thumbnailOverlayProgressBarViewModel", "startPercent")
        ?: return video
    return at((duration * watched * 10).toLong())
}
