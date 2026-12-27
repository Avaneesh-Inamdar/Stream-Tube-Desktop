package com.streamtube.app.ui.screens.watch

import android.text.Layout
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.Player
import androidx.media3.common.text.Cue
import androidx.media3.common.text.CueGroup
import java.util.IdentityHashMap

/** How far from the side edge captions sit when aligned left or right. */
private const val SIDE_MARGIN = 0.05f

/** Maps an unknown saved value to the middle, like the desktop player. */
fun normalizeCaptionAlign(value: String): String = when (value) {
    "left", "right" -> value
    else -> "center"
}

/** Moves a text cue to the chosen side by overriding where its box is anchored. */
fun alignCaptionCue(cue: Cue, align: String): Cue {
    if (cue.bitmap != null || cue.text.isNullOrEmpty()) return cue
    val b = cue.buildUpon().setSize(Cue.DIMEN_UNSET)
    when (normalizeCaptionAlign(align)) {
        "left" -> b
            .setTextAlignment(Layout.Alignment.ALIGN_NORMAL)
            .setMultiRowAlignment(Layout.Alignment.ALIGN_NORMAL)
            .setPosition(SIDE_MARGIN)
            .setPositionAnchor(Cue.ANCHOR_TYPE_START)
        "right" -> b
            .setTextAlignment(Layout.Alignment.ALIGN_OPPOSITE)
            .setMultiRowAlignment(Layout.Alignment.ALIGN_OPPOSITE)
            .setPosition(1f - SIDE_MARGIN)
            .setPositionAnchor(Cue.ANCHOR_TYPE_END)
        else -> b
            .setTextAlignment(Layout.Alignment.ALIGN_CENTER)
            .setMultiRowAlignment(Layout.Alignment.ALIGN_CENTER)
            .setPosition(0.5f)
            .setPositionAnchor(Cue.ANCHOR_TYPE_MIDDLE)
    }
    return b.build()
}

fun alignCaptionGroup(group: CueGroup, align: String): CueGroup =
    CueGroup(group.cues.map { alignCaptionCue(it, align) }, group.presentationTimeUs)

/**
 * Forwards every player call to the real player, but rewrites subtitle cues so the caption
 * alignment setting applies to all caption tracks and updates while they are on screen.
 */
class CaptionAlignPlayer(delegate: Player, initialAlign: String = "center") : ForwardingPlayer(delegate) {
    var align: String = normalizeCaptionAlign(initialAlign)
        set(value) {
            val normalized = normalizeCaptionAlign(value)
            if (field == normalized) return
            field = normalized
            val cues = lastCues ?: return
            wrappers.values.toList().forEach { it.redraw(cues) }
        }

    private val wrappers = IdentityHashMap<Player.Listener, AligningListener>()
    private var lastCues: CueGroup? = null

    override fun addListener(listener: Player.Listener) {
        val wrapper = AligningListener(listener)
        wrappers[listener] = wrapper
        super.addListener(wrapper)
    }

    override fun removeListener(listener: Player.Listener) {
        val wrapper = wrappers.remove(listener) ?: return
        super.removeListener(wrapper)
    }

    private inner class AligningListener(private val target: Player.Listener) : Player.Listener by target {
        override fun onCues(cueGroup: CueGroup) {
            lastCues = cueGroup
            target.onCues(alignCaptionGroup(cueGroup, align))
        }

        @Suppress("DEPRECATION", "OVERRIDE_DEPRECATION")
        override fun onCues(cues: MutableList<Cue>) {
            target.onCues(cues.map { alignCaptionCue(it, align) }.toMutableList())
        }

        fun redraw(cueGroup: CueGroup) {
            target.onCues(alignCaptionGroup(cueGroup, align))
        }
    }
}
