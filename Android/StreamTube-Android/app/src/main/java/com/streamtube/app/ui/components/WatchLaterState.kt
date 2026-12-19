package com.streamtube.app.ui.components

internal enum class WatchLaterState(val pillLabel: String, val menuLabel: String) {
    Checking("Checking…", "Checking Watch later…"),
    Retry("Retry", "Retry Watch later"),
    Saved("Saved", "Remove from Watch later on YouTube"),
    Unsaved("Watch later", "Save to Watch later on YouTube"),
    Updating("Updating…", "Updating Watch later…");

    val enabled get() = this != Checking && this != Updating

    companion object {
        fun from(saved: Boolean) = if (saved) Saved else Unsaved
    }
}
