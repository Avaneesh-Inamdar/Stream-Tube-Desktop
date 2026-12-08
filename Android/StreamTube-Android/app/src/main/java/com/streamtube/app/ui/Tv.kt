package com.streamtube.app.ui

import android.app.UiModeManager
import android.content.Context
import android.content.pm.PackageManager
import android.content.res.Configuration
import androidx.compose.foundation.IndicationNodeFactory
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusGroup
import androidx.compose.foundation.interaction.FocusInteraction
import androidx.compose.foundation.interaction.InteractionSource
import androidx.compose.foundation.interaction.PressInteraction
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.node.DelegatableNode
import androidx.compose.ui.node.DrawModifierNode
import androidx.compose.ui.node.invalidateDraw
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch

/** True on a television: the app is driven by a remote's D-pad and laid out for a far screen. */
val LocalIsTv = staticCompositionLocalOf { false }

/** Whether this device is a TV. [mode] is Settings › Appearance › TV mode: "auto", "on" or "off". */
fun isTelevision(context: Context, mode: String = "auto"): Boolean = when (mode) {
    "on" -> true
    "off" -> false
    else -> {
        val ui = context.getSystemService(Context.UI_MODE_SERVICE) as? UiModeManager
        ui?.currentModeType == Configuration.UI_MODE_TYPE_TELEVISION ||
            context.packageManager.hasSystemFeature(PackageManager.FEATURE_LEANBACK)
    }
}

/**
 * What a focused item looks like on a TV: a bright ring and a light wash, readable from the sofa.
 * Replaces the ripple, whose focus tint is too faint for a remote.
 */
data class TvFocusIndication(val ring: Color) : IndicationNodeFactory {
    override fun create(interactionSource: InteractionSource): DelegatableNode = TvFocusNode(interactionSource, ring)
}

private class TvFocusNode(private val source: InteractionSource, private val ring: Color) : Modifier.Node(), DrawModifierNode {
    private var focused = false
    private var pressed = false

    override fun onAttach() {
        coroutineScope.launch {
            var focus = 0
            var press = 0
            source.interactions.collect { i ->
                when (i) {
                    is FocusInteraction.Focus -> focus++
                    is FocusInteraction.Unfocus -> focus--
                    is PressInteraction.Press -> press++
                    is PressInteraction.Release, is PressInteraction.Cancel -> press--
                }
                val f = focus > 0
                val p = press > 0
                if (f != focused || p != pressed) {
                    focused = f; pressed = p
                    invalidateDraw()
                }
            }
        }
    }

    override fun ContentDrawScope.draw() {
        drawContent()
        if (!focused && !pressed) return
        // Round buttons get a round ring; everything else a rounded rectangle.
        val round = kotlin.math.abs(size.width - size.height) < 4.dp.toPx()
        val radius = CornerRadius(if (round) size.minDimension / 2 else 10.dp.toPx().coerceAtMost(size.minDimension / 2))
        drawRoundRect(ring.copy(alpha = if (pressed) 0.26f else 0.12f), cornerRadius = radius)
        if (focused) {
            // A thin contrasting line outside the ring keeps it visible over thumbnails and video.
            val edge = 1.dp.toPx()
            val w = 3.dp.toPx()
            val outline = if (ring.luminance() > 0.5f) Color.Black.copy(alpha = 0.55f) else Color.White.copy(alpha = 0.55f)
            drawRoundRect(outline, Offset(edge / 2, edge / 2), Size(size.width - edge, size.height - edge), radius, Stroke(edge))
            drawRoundRect(ring, Offset(edge + w / 2, edge + w / 2), Size(size.width - 2 * edge - w, size.height - 2 * edge - w), radius, Stroke(w))
        }
    }
}

internal data class TvRailItem(val key: String, val label: String, val icon: ImageVector, val iconSelected: ImageVector = icon, val onClick: () -> Unit)

/** The TV's navigation: a rail down the left edge with search, the tabs and settings. */
@Composable
internal fun TvRail(
    tabs: List<TvRailItem>, selectedKey: String?, onSearch: () -> Unit, onSettings: () -> Unit,
    modifier: Modifier = Modifier,
    /** Take the focus when the rail first shows: a TV has no touch to start from. */
    autoFocus: Boolean = false,
    onFocusChanged: (Boolean) -> Unit = {},
    /** Focuses the current tab's entry. */
    first: FocusRequester = remember { FocusRequester() },
) {
    LaunchedEffect(Unit) { if (autoFocus) runCatching { first.requestFocus() } }
    Column(
        modifier.fillMaxHeight().width(96.dp).background(MaterialTheme.colorScheme.surfaceContainerLow)
            .onFocusChanged { onFocusChanged(it.hasFocus) }.focusGroup().verticalScroll(rememberScrollState()).padding(vertical = 20.dp, horizontal = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterVertically),
    ) {
        RailEntry(TvRailItem("search", "Search", Icons.Outlined.Search, onClick = onSearch), selected = false)
        Spacer(Modifier.height(10.dp))
        tabs.forEach { t ->
            val selected = t.key == selectedKey
            RailEntry(t, selected, if (selected || (selectedKey == null && t === tabs.first())) Modifier.focusRequester(first) else Modifier)
        }
        Spacer(Modifier.height(10.dp))
        RailEntry(TvRailItem("settings", "Settings", Icons.Outlined.Settings, onClick = onSettings), selected = false)
    }
}

@Composable
private fun RailEntry(item: TvRailItem, selected: Boolean, modifier: Modifier = Modifier) {
    val tint = if (selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurface
    Column(
        modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp))
            .background(if (selected) MaterialTheme.colorScheme.primary.copy(alpha = 0.14f) else Color.Transparent)
            .clickable(onClick = item.onClick).padding(vertical = 10.dp, horizontal = 2.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Icon(if (selected) item.iconSelected else item.icon, null, Modifier.size(26.dp), tint = tint)
        Spacer(Modifier.height(4.dp))
        Text(item.label, fontSize = 11.sp, lineHeight = 14.sp, maxLines = 1, color = tint, fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal)
    }
}
