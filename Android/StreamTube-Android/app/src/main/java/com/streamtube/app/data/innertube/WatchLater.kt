package com.streamtube.app.data.innertube

import com.streamtube.app.data.innertube.J.get
import com.streamtube.app.data.model.PagedResult
import com.streamtube.app.data.model.VideoItem
import kotlinx.serialization.json.JsonElement
import org.schabi.newpipe.extractor.Page

internal fun parseWatchLater(response: JsonElement, token: String? = null): PagedResult<VideoItem> {
    if (J.bool(J.at(response, "/responseContext/mainAppWebResponseContext/loggedOut")) == true) {
        error("Sign in again to see Watch later.")
    }
    val failure = "YouTube couldn't load Watch later."
    if (J.findAll(response["alerts"], "type").any { J.str(it) == "ERROR" }) error(failure)

    val contents = response["contents"]
    val playlist = J.find(contents, "playlistVideoListRenderer")
    val rows = if (token == null) playlist ?: contents else response["continuationContents"]
        ?: response["onResponseReceivedActions"] ?: response["onResponseReceivedCommands"]
    val page = Items.collect(rows ?: error(failure))
    val videos = page.items.filterIsInstance<VideoItem>().filter { it.id.isNotBlank() }
    if (videos.isEmpty() && token == null && playlist == null &&
        J.find(response, "entityMetadataRenderer") == null && J.find(response, "playlistMetadataRenderer") == null
    ) error(failure)
    val next = page.continuation?.takeIf { it.isNotBlank() && it != token }
    return PagedResult(videos, next?.let { Page(it) })
}
