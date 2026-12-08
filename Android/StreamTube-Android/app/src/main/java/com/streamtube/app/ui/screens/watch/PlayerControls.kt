package com.streamtube.app.ui.screens.watch

import android.app.Activity
import android.content.Context
import android.media.AudioManager
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.displayCutoutPadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material.icons.filled.BrightnessMedium
import androidx.compose.material.icons.filled.ClosedCaption
import androidx.compose.material.icons.filled.FastForward
import androidx.compose.material.icons.filled.Fullscreen
import androidx.compose.material.icons.filled.FullscreenExit
import androidx.compose.material.icons.filled.KeyboardArrowDown
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Replay
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.outlined.ClosedCaptionOff
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.SkipPrevious
import androidx.compose.material.icons.rounded.SkipNext
import androidx.compose.material.icons.rounded.Replay
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Fullscreen
import androidx.compose.material.icons.rounded.FullscreenExit
import androidx.compose.material.icons.rounded.KeyboardDoubleArrowRight
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.streamtube.app.player.PlayerManager
import com.streamtube.app.player.PlayerState
import com.streamtube.app.ui.LocalSettings
import com.streamtube.app.util.Format
import com.streamtube.app.util.speed
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

private enum class SeekSide { Back, Forward }

/** The remote's number keys, 0 to 9. */
private val digitKeys = listOf(Key.Zero, Key.One, Key.Two, Key.Three, Key.Four, Key.Five, Key.Six, Key.Seven, Key.Eight, Key.Nine)

/** The see-through dark circle behind each control, as in YouTube's 2025 player. */
private val ControlBg = Color.Black.copy(alpha = 0.4f)

/**
 * Everything drawn over the video: the controls shade, double-tap seeking, hold for 2x,
 * fullscreen swipe controls, the seek bar with previews, and SponsorBlock's skip button.
 */
@Composable
fun PlayerControls(
    manager: PlayerManager,
    state: PlayerState,
    fullscreen: Boolean,
    onToggleFullscreen: () -> Unit,
    onCollapse: () -> Unit,
    onOpenSettings: () -> Unit,
    onOpenChapters: () -> Unit,
    modifier: Modifier = Modifier,
    /** Like, dislike, comments, save and share, under the seek bar in fullscreen (as on YouTube). */
    fullscreenActions: (@Composable () -> Unit)? = null,
    /** Fullscreen: swiping up on the video shows More videos. */
    onSwipeUp: () -> Unit = {},
    /** Fullscreen: swiping down closes More videos, else leaves fullscreen (when that setting is on). */
    onSwipeDown: () -> Unit = {},
    /** TV: Down on the player shows More videos; false when there are none to show. */
    onTvDown: () -> Boolean = { false },
    /** Something lies over the player (TV: the More videos shelf): the controls step aside. */
    covered: Boolean = false,
    /** Fullscreen: tapping the title opens the description beside the video, as on YouTube. */
    onTitleClick: () -> Unit = {},
    /** TV: the player's own focus stop. While it has the focus the remote drives playback directly. */
    tvRoot: FocusRequester? = null,
    /** TV: hands the player sheet what Back does here first. */
    onTvBack: ((() -> Boolean)?) -> Unit = {},
) {
    val appActions = com.streamtube.app.ui.LocalActions.current
    val container = com.streamtube.app.ui.LocalContainer.current
    val uiScope = rememberCoroutineScope()
    val settings = LocalSettings.current
    val progress by manager.progress.collectAsState()
    val context = LocalContext.current
    var visible by remember { mutableStateOf(true) }
    var interaction by remember { mutableIntStateOf(0) }
    var scrubMs by remember { mutableStateOf<Long?>(null) }
    var seekSide by remember { mutableStateOf<SeekSide?>(null) }
    var seekAmount by remember { mutableIntStateOf(0) }
    var seekTick by remember { mutableIntStateOf(0) }
    var holding by remember { mutableStateOf(false) }
    var swipe by remember { mutableStateOf<Pair<ImageVector, Float>?>(null) }
    val step = settings.doubleTapSeekSec

    // Auto-hide while playing.
    LaunchedEffect(visible, interaction, state.isPlaying, scrubMs) {
        if (visible && state.isPlaying && scrubMs == null) {
            delay(settings.controlsTimeoutSec * 1000L)
            visible = false
        }
    }
    LaunchedEffect(seekTick) {
        if (seekSide != null) {
            delay(800)
            seekSide = null
            seekAmount = 0
        }
    }
    // TV: seeking from the bare video shows where it landed on a thin timeline.
    var timeline by remember { mutableStateOf(false) }
    var timelineTick by remember { mutableIntStateOf(0) }
    LaunchedEffect(timelineTick) { if (timelineTick > 0) { timeline = true; delay(1500); timeline = false } }
    val latestState by rememberUpdatedState(state)
    val latestSettings by rememberUpdatedState(settings)
    val latestStep by rememberUpdatedState(step)
    val tapScope = rememberCoroutineScope()
    val latestSwipeUp by rememberUpdatedState(onSwipeUp)
    val latestSwipeDown by rememberUpdatedState(onSwipeDown)
    val latestTvDown by rememberUpdatedState(onTvDown)

    // TV remote. On the player itself: OK plays or pauses, left and right seek, up brings the
    // controls, which are then walked with the D-pad like any other screen, and down shows the
    // recommended videos (or the controls, when there are none).
    val tv = tvRoot != null
    val playFocus = remember { FocusRequester() }
    // As on YouTube's TV app the controls open on the seek bar, so left and right keep seeking;
    // a live stream (or no seek bar) opens on Play.
    val seekFocus = remember { FocusRequester() }
    fun focusControls() {
        if (runCatching { seekFocus.requestFocus() }.isFailure) runCatching { playFocus.requestFocus() }
    }
    var rootFocused by remember { mutableStateOf(false) }
    var focusInside by remember { mutableStateOf(false) }
    var seekbarFocused by remember { mutableStateOf(false) }
    fun keySeek(forward: Boolean, repeat: Int) {
        if (state.current?.isLive == true) return
        // Holding the button down speeds the seek up.
        val amount = step * (1 + repeat / 8).coerceAtMost(6)
        manager.seekBy(if (forward) amount * 1000L else -amount * 1000L)
        val side = if (forward) SeekSide.Forward else SeekSide.Back
        if (seekSide == side) seekAmount += amount else { seekSide = side; seekAmount = amount }
        seekTick++
        if (!visible) timelineTick++
    }
    val tvKeys = if (tvRoot == null) Modifier else Modifier
        .onPreviewKeyEvent { e ->
            val down = e.type == KeyEventType.KeyDown
            val ok = e.key == Key.DirectionCenter || e.key == Key.Enter || e.key == Key.NumPadEnter
            if (down) interaction++

            if (ok && state.autoplayIn > 0 && state.upNext != null) {
                if (down && e.nativeKeyEvent.repeatCount == 0) manager.playUpNext()
                return@onPreviewKeyEvent true
            }
            if (!rootFocused) return@onPreviewKeyEvent false
            when {
                ok -> {
                    if (down && e.nativeKeyEvent.repeatCount == 0) {
                        if (state.skipPrompt != null) manager.skipPrompted() else { manager.togglePlay(); visible = true }
                    }
                    true
                }
                e.key == Key.DirectionLeft || e.key == Key.DirectionRight -> {
                    if (down) keySeek(e.key == Key.DirectionRight, e.nativeKeyEvent.repeatCount)
                    true
                }
                e.key == Key.DirectionUp || e.key == Key.DirectionDown -> {
                    // Brings the controls up, or steps into them when they're already showing.
                    if (down && e.nativeKeyEvent.repeatCount == 0) when {
                        !visible && e.key == Key.DirectionDown && latestTvDown() -> {}
                        !visible -> visible = true
                        else -> focusControls()
                    }
                    true
                }
                // 0-9 jump to that tenth of the video, like YouTube.
                e.key in digitKeys && state.current?.isLive != true && progress.durationMs > 0 -> {
                    if (down && e.nativeKeyEvent.repeatCount == 0) {
                        manager.seekTo(progress.durationMs * digitKeys.indexOf(e.key) / 10)
                        if (!visible) timelineTick++
                    }
                    true
                }
                else -> false
            }
        }
        .focusRequester(tvRoot)
        .onFocusChanged { rootFocused = it.isFocused; focusInside = it.hasFocus }
        .focusable()
    if (tvRoot != null) {
        // Back cancels the countdown, then puts the controls away; only then does it leave the player.
        // (Back reaches the app as a back gesture, not a key, so it goes through the sheet's handler.)
        val back by rememberUpdatedState({
            when {
                latestState.autoplayIn > 0 -> { manager.cancelAutoplay(); true }
                visible && scrubMs == null && latestState.isPlaying -> { visible = false; true }
                else -> false
            }
        })
        androidx.compose.runtime.DisposableEffect(Unit) {
            onTvBack { back() }
            onDispose { onTvBack(null) }
        }
        LaunchedEffect(Unit) { runCatching { tvRoot.requestFocus() } }
        LaunchedEffect(visible) {
            if (visible) { if (rootFocused) focusControls() }
            else if (focusInside) runCatching { tvRoot.requestFocus() }
        }
    }

    BoxWithConstraints(modifier.fillMaxSize().then(tvKeys)) {
        // Gesture layer.
        Box(
            Modifier.fillMaxSize()
                .pointerInput(Unit) {
                    // YouTube's taps: one tap shows or hides the controls; a double tap on the left or
                    // right seeks; while that seek is showing, each further tap on the same side seeks
                    // again at once. Sides come from the player's size now, never a stale one.
                    var lastUpAt = 0L
                    var lastUpPos = Offset.Zero
                    var pendingTap: kotlinx.coroutines.Job? = null
                    val slop = 48.dp.toPx()
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false)
                        val up = withTimeoutOrNull(viewConfiguration.longPressTimeoutMillis) { waitForUpOrCancellation() }
                        if (up == null) {
                            // Held (or dragged away): hold for 2x while it stays down.
                            val s = latestSettings
                            val pressed = currentEvent.changes.any { it.pressed }
                            if (pressed && s.holdForSpeed && latestState.isPlaying && latestState.current?.isLive != true &&
                                currentEvent.changes.none { it.isConsumed }) {
                                pendingTap?.cancel()
                                holding = true
                                manager.player.setPlaybackSpeed(s.holdSpeed)
                                visible = false
                                waitForUpOrCancellation()
                                holding = false
                                manager.player.setPlaybackSpeed(latestState.speed.takeIf { it != s.holdSpeed } ?: 1f)
                            }
                            return@awaitEachGesture
                        }
                        val w = size.width.toFloat()
                        val x = up.position.x
                        val side = when {
                            x < w * 0.4f -> SeekSide.Back
                            x > w * 0.6f -> SeekSide.Forward
                            else -> null
                        }
                        val stepMs = latestStep * 1000L
                        val now = up.uptimeMillis
                        val quick = now - lastUpAt < viewConfiguration.doubleTapTimeoutMillis + 100 && (up.position - lastUpPos).getDistance() < slop * 3
                        val active = seekSide
                        when {
                            active != null && side == active -> {
                                pendingTap?.cancel()
                                manager.seekBy(if (side == SeekSide.Back) -stepMs else stepMs)
                                seekAmount += latestStep; seekTick++
                            }
                            quick && pendingTap?.isActive == true -> {
                                pendingTap?.cancel()
                                if (side != null) {
                                    manager.seekBy(if (side == SeekSide.Back) -stepMs else stepMs)
                                    seekSide = side; seekAmount = latestStep; seekTick++
                                    visible = false
                                } else {
                                    manager.togglePlay(); visible = true; interaction++
                                }
                            }
                            else -> {
                                seekSide = null
                                pendingTap = tapScope.launch {
                                    delay(viewConfiguration.doubleTapTimeoutMillis)
                                    visible = !visible; interaction++
                                }
                            }
                        }
                        lastUpAt = now
                        lastUpPos = up.position
                    }
                }
                .then(
                    if (fullscreen) Modifier.pointerInput(settings.swipeBrightness, settings.swipeVolume, settings.swipeToDismissFullscreen) {
                        var mode = 0 // 1 brightness, 2 volume, 3 dismiss / more videos
                        var startY = 0f
                        var value = 0f
                        val audio = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
                        val maxVol = audio.getStreamMaxVolume(AudioManager.STREAM_MUSIC).toFloat()
                        detectVerticalDragGestures(
                            onDragStart = { o ->
                                val w = size.width.toFloat()
                                val h = size.height.toFloat()
                                startY = o.y
                                mode = when {
                                    o.y > h * 0.72f -> 3
                                    o.x < w * 0.28f && settings.swipeBrightness -> 1
                                    o.x > w * 0.72f && settings.swipeVolume -> 2
                                    else -> 3
                                }
                                value = when (mode) {
                                    1 -> currentBrightness(context)
                                    2 -> audio.getStreamVolume(AudioManager.STREAM_MUSIC) / maxVol
                                    else -> 0f
                                }
                            },
                            onDragEnd = {
                                if (mode == 3) {
                                    if (value < -0.06f) latestSwipeUp()
                                    else if (value > 0.10f) latestSwipeDown()
                                }
                                swipe = null; mode = 0
                            },
                            onDragCancel = { swipe = null; mode = 0 },
                            onVerticalDrag = { change, dy ->
                                change.consume()
                                val h = size.height.toFloat().coerceAtLeast(1f)
                                when (mode) {
                                    1 -> {
                                        value = (value - dy / (h * 0.8f)).coerceIn(0.01f, 1f)
                                        setBrightness(context, value)
                                        swipe = Icons.Filled.BrightnessMedium to value
                                    }
                                    2 -> {
                                        value = (value - dy / (h * 0.8f)).coerceIn(0f, 1f)
                                        audio.setStreamVolume(AudioManager.STREAM_MUSIC, (value * maxVol).roundToInt(), 0)
                                        swipe = Icons.AutoMirrored.Filled.VolumeUp to value
                                    }
                                    3 -> value = (change.position.y - startY) / h
                                }
                            },
                        )
                    } else Modifier
                )
        )

        // Double-tap seek feedback.
        AnimatedVisibility(seekSide == SeekSide.Back, Modifier.align(Alignment.CenterStart).fillMaxHeight().width(maxWidth * 0.4f), enter = fadeIn(), exit = fadeOut()) {
            SeekRipple(seekAmount, forward = false)
        }
        AnimatedVisibility(seekSide == SeekSide.Forward, Modifier.align(Alignment.CenterEnd).fillMaxHeight().width(maxWidth * 0.4f), enter = fadeIn(), exit = fadeOut()) {
            SeekRipple(seekAmount, forward = true)
        }

        // TV: where a seek from the bare video landed.
        AnimatedVisibility(
            tv && timeline && !visible && state.current?.isLive != true,
            Modifier.align(Alignment.BottomStart).fillMaxWidth().padding(horizontal = 40.dp, vertical = 28.dp),
            enter = fadeIn(), exit = fadeOut(),
        ) {
            Column {
                Text(
                    Format.position(progress.positionMs) + " / " + Format.position(progress.durationMs),
                    color = Color.White, fontSize = 13.sp, fontWeight = FontWeight.Medium,
                    modifier = Modifier.padding(bottom = 6.dp).clip(RoundedCornerShape(14.dp)).background(ControlBg).padding(horizontal = 10.dp, vertical = 5.dp),
                )
                Seekbar(
                    positionMs = progress.positionMs, bufferedMs = progress.bufferedMs, durationMs = progress.durationMs,
                    segments = if (settings.sbEnabled) state.segments else emptyList(),
                    chapters = if (settings.seekbarChapters) state.details?.chapters.orEmpty() else emptyList(),
                    showThumb = true, scrubMs = null, onScrub = {}, onSeek = {},
                )
            }
        }

        // Hold-for-speed pill.
        AnimatedVisibility(holding, Modifier.align(Alignment.TopCenter).padding(top = 14.dp), enter = fadeIn() + scaleIn(initialScale = 0.9f), exit = fadeOut()) {
            Pill { Text(Format.speed(settings.holdSpeed), color = Color.White, fontWeight = FontWeight.SemiBold, fontSize = 14.sp); Icon(Icons.Filled.FastForward, null, tint = Color.White, modifier = Modifier.size(18.dp)) }
        }

        // Brightness / volume indicator.
        swipe?.let { (icon, v) ->
            Box(Modifier.align(Alignment.TopCenter).padding(top = 24.dp)) {
                Pill {
                    Icon(icon, null, tint = Color.White, modifier = Modifier.size(20.dp))
                    Spacer(Modifier.width(10.dp))
                    LinearProgressIndicator(progress = { v }, modifier = Modifier.width(120.dp).height(4.dp).clip(CircleShape), color = Color.White, trackColor = Color.White.copy(alpha = 0.3f))
                }
            }
        }

        // Main controls.
        AnimatedVisibility(
            visible = (visible || scrubMs != null) && !covered,
            enter = fadeIn(tween(150)),
            exit = fadeOut(tween(150)),
            modifier = Modifier.fillMaxSize(),
        ) {
            // TV: keep the controls clear of the edges some sets crop.
            val fsPad = if (tv) Modifier.padding(horizontal = 24.dp, vertical = 10.dp) else if (fullscreen) Modifier.displayCutoutPadding().navigationBarsPadding() else Modifier
            Box(Modifier.fillMaxSize()) {
                Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.32f)))
                // Top row
                Row(
                    fsPad.fillMaxWidth().align(Alignment.TopStart).padding(horizontal = 4.dp, vertical = if (fullscreen) 12.dp else 2.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(Modifier.padding(6.dp)) {
                        CircleButton(Icons.Rounded.KeyboardArrowDown, "Minimize", 40.dp) { if (fullscreen && !tv) onToggleFullscreen() else onCollapse() }
                    }
                    if (fullscreen && settings.showTitleInPlayer) {
                        Column(Modifier.weight(1f).padding(start = 4.dp).clip(RoundedCornerShape(8.dp)).clickable { interaction++; onTitleClick() }.padding(horizontal = 4.dp, vertical = 2.dp)) {
                            Text(state.current?.title.orEmpty(), color = Color.White, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(state.current?.channelName.orEmpty(), color = Color.White.copy(alpha = 0.75f), style = MaterialTheme.typography.bodySmall, maxLines = 1)
                        }
                    } else Spacer(Modifier.weight(1f))
                    // Autoplay switch, captions and settings: the top-right of YouTube's player, on one pill.
                    Row(
                        Modifier.padding(end = 6.dp).height(40.dp).clip(RoundedCornerShape(20.dp)).background(ControlBg).padding(horizontal = 2.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                    if (state.current?.isLive != true) {
                        androidx.compose.material3.Switch(
                            checked = settings.autoplayNext,
                            onCheckedChange = { on ->
                                interaction++
                                uiScope.launch { container.settings.set(com.streamtube.app.data.prefs.K.autoplayNext, on) }
                                appActions.toast(if (on) "Autoplay is on" else "Autoplay is off")
                            },
                            thumbContent = {
                                Icon(if (settings.autoplayNext) Icons.Filled.PlayArrow else Icons.Filled.Pause, null, Modifier.size(14.dp))
                            },
                            colors = androidx.compose.material3.SwitchDefaults.colors(
                                checkedTrackColor = Color.White.copy(alpha = 0.5f), checkedThumbColor = Color.White, checkedIconColor = Color.Black,
                                uncheckedTrackColor = Color.White.copy(alpha = 0.2f), uncheckedThumbColor = Color.White.copy(alpha = 0.9f),
                                uncheckedIconColor = Color.Black, uncheckedBorderColor = Color.Transparent,
                            ),
                            modifier = Modifier.scale(0.72f).semantics { contentDescription = "Autoplay" },
                        )
                    }
                    IconButton(onClick = {
                        interaction++
                        when {
                            state.captions.isEmpty() -> appActions.toast("Captions aren't available for this video")
                            state.selectedCaption != null -> manager.selectCaption(null)
                            else -> manager.selectCaption(state.captions.firstOrNull { it.language?.startsWith(java.util.Locale.getDefault().language) == true }?.id ?: state.captions.first().id)
                        }
                    }, modifier = Modifier.size(40.dp)) {
                        Icon(
                            if (state.selectedCaption != null) Icons.Filled.ClosedCaption else Icons.Outlined.ClosedCaptionOff, "Captions",
                            tint = Color.White.copy(alpha = if (state.captions.isEmpty()) 0.5f else 1f), modifier = Modifier.size(22.dp),
                        )
                    }
                    IconButton(onClick = { interaction++; onOpenSettings() }, modifier = Modifier.size(40.dp)) { Icon(Icons.Rounded.Settings, "Settings", tint = Color.White, modifier = Modifier.size(22.dp)) }
                    }
                }

                // Center row
                Row(Modifier.align(Alignment.Center), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(if (fullscreen) 56.dp else 36.dp)) {
                    CircleButton(Icons.Rounded.SkipPrevious, "Previous", 52.dp, enabled = state.hasPrevious || progress.positionMs > 3000) { manager.previous(); interaction++ }
                    Box(Modifier.size(68.dp), contentAlignment = Alignment.Center) {
                        val busy = state.buffering || state.loading
                        if (busy) CircularProgressIndicator(color = Color.White, strokeWidth = 3.dp, modifier = Modifier.size(52.dp))
                        // TV: the button stays in place while buffering, so the remote's focus isn't dropped.
                        if (!busy || tv) {
                            Box(Modifier.size(68.dp).clip(CircleShape).background(if (busy) Color.Transparent else ControlBg).focusRequester(playFocus).clickable { manager.togglePlay(); interaction++ }, contentAlignment = Alignment.Center) {
                                if (!busy) AnimatedContent(
                                    targetState = when { state.ended -> 2; state.isPlaying -> 1; else -> 0 },
                                    transitionSpec = { (scaleIn(initialScale = 0.6f) + fadeIn()) togetherWith (scaleOut(targetScale = 0.6f) + fadeOut()) },
                                    label = "playIcon",
                                ) { s ->
                                    Icon(
                                        when (s) { 2 -> Icons.Rounded.Replay; 1 -> Icons.Rounded.Pause; else -> Icons.Rounded.PlayArrow },
                                        if (s == 1) "Pause" else "Play", tint = Color.White, modifier = Modifier.size(44.dp),
                                    )
                                }
                            }
                        }
                    }
                    CircleButton(Icons.Rounded.SkipNext, "Next", 52.dp, enabled = state.hasNext) { manager.next(); interaction++ }
                }

                // Bottom row: time, chapter, fullscreen (fullscreen icon pinned to the right)
                Column(fsPad.align(Alignment.BottomStart).fillMaxWidth().padding(bottom = if (fullscreen) 16.dp else 10.dp)) {
                    Row(Modifier.fillMaxWidth().padding(start = 14.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                        Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically) {
                            val live = state.current?.isLive == true
                            if (live) {
                                Box(Modifier.clip(RoundedCornerShape(4.dp)).background(Color(0xFFCC0000)).padding(horizontal = 6.dp, vertical = 2.dp)) {
                                    Text("LIVE", color = Color.White, fontSize = 12.sp, fontWeight = FontWeight.Bold)
                                }
                            } else {
                                Text(
                                    Format.position(scrubMs ?: progress.positionMs) + " / " + Format.position(progress.durationMs),
                                    color = Color.White, fontSize = 13.sp, fontWeight = FontWeight.Medium, maxLines = 1,
                                    modifier = Modifier.clip(RoundedCornerShape(14.dp)).background(ControlBg).padding(horizontal = 10.dp, vertical = 5.dp),
                                )
                            }
                            val chapters = state.details?.chapters.orEmpty()
                            val chapter = chapters.lastOrNull { it.startSec * 1000 <= progress.positionMs }
                            if (chapter != null && !settings.hideChapters) {
                                Text("  •  ", color = Color.White.copy(alpha = 0.7f), fontSize = 13.sp)
                                Row(Modifier.weight(1f, fill = false).clip(RoundedCornerShape(6.dp)).clickable { onOpenChapters() }, verticalAlignment = Alignment.CenterVertically) {
                                    Text(chapter.title, color = Color.White, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, false))
                                    Icon(Icons.Rounded.ChevronRight, null, tint = Color.White, modifier = Modifier.size(18.dp))
                                }
                            }
                        }
                        if (!tv) Box(Modifier.padding(end = 4.dp)) {
                            CircleButton(if (fullscreen) Icons.Rounded.FullscreenExit else Icons.Rounded.Fullscreen, "Fullscreen", 40.dp) { interaction++; onToggleFullscreen() }
                        }
                    }
                    if (fullscreen && state.current?.isLive != true) {
                        Seekbar(
                            positionMs = progress.positionMs, bufferedMs = progress.bufferedMs, durationMs = progress.durationMs,
                            segments = if (settings.sbEnabled) state.segments else emptyList(),
                            chapters = if (settings.seekbarChapters) state.details?.chapters.orEmpty() else emptyList(),
                            showThumb = true, scrubMs = scrubMs,
                            onScrub = { scrubMs = it; interaction++ }, onSeek = { manager.seekTo(it) },
                            // TV: the seek bar takes the focus; left and right seek from it.
                            modifier = Modifier.padding(horizontal = 16.dp).then(
                                if (!tv) Modifier else Modifier
                                    .onFocusChanged { seekbarFocused = it.isFocused }
                                    .onKeyEvent { e ->
                                        val down = e.type == KeyEventType.KeyDown
                                        when (e.key) {
                                            Key.DirectionLeft, Key.DirectionRight -> { if (down) keySeek(e.key == Key.DirectionRight, e.nativeKeyEvent.repeatCount); true }
                                            // OK on the seek bar plays or pauses, as on the video itself.
                                            Key.DirectionCenter, Key.Enter, Key.NumPadEnter -> {
                                                if (down && e.nativeKeyEvent.repeatCount == 0) { manager.togglePlay(); interaction++ }
                                                true
                                            }
                                            else -> false
                                        }
                                    }
                                    .focusRequester(seekFocus)
                                    .focusable()
                                    .background(if (seekbarFocused) Color.White.copy(alpha = 0.22f) else Color.Transparent, RoundedCornerShape(12.dp))
                            ),
                        )
                    }
                    if (fullscreen && fullscreenActions != null) {
                        // TV: down from this last row opens the recommended videos.
                        Box(
                            Modifier.padding(top = 6.dp).then(
                                if (!tv) Modifier else Modifier.onKeyEvent { e ->
                                    e.key == Key.DirectionDown && e.type == KeyEventType.KeyDown && e.nativeKeyEvent.repeatCount == 0 && latestTvDown()
                                }
                            )
                        ) { fullscreenActions() }
                    }
                }
            }
        }

        // Non-fullscreen seek bar sits on the bottom edge of the video, like YouTube.
        if (!fullscreen && state.current?.isLive != true) {
            Seekbar(
                positionMs = progress.positionMs, bufferedMs = progress.bufferedMs, durationMs = progress.durationMs,
                segments = if (settings.sbEnabled) state.segments else emptyList(),
                chapters = if (settings.seekbarChapters) state.details?.chapters.orEmpty() else emptyList(),
                showThumb = visible || scrubMs != null, scrubMs = scrubMs,
                onScrub = { scrubMs = it; interaction++ }, onSeek = { manager.seekTo(it) },
                modifier = Modifier.align(Alignment.BottomStart).offset(y = 11.dp),
            )
        }

        // Scrub preview.
        scrubMs?.let { ms ->
            val frac = (ms.toFloat() / progress.durationMs.coerceAtLeast(1)).coerceIn(0f, 1f)
            BoxWithConstraints(Modifier.fillMaxSize()) {
                val previewW = 170.dp
                val x = (maxWidth * frac - previewW / 2).coerceIn(8.dp, maxWidth - previewW - 8.dp)
                ScrubPreview(
                    ms, progress.durationMs, state.details?.storyboards.orEmpty(), state.details?.chapters.orEmpty(),
                    showThumbnail = settings.seekbarThumbnails,
                    modifier = Modifier.align(Alignment.BottomStart).offset(x = x, y = if (fullscreen) (-130).dp else (-30).dp).width(previewW),
                )
            }
        }

        // SponsorBlock skip prompt.
        AnimatedVisibility(
            state.skipPrompt != null,
            Modifier.align(Alignment.BottomEnd).padding(end = 12.dp, bottom = if (fullscreen) 140.dp else 40.dp),
            enter = slideInHorizontally { it / 2 } + fadeIn(), exit = slideOutHorizontally { it / 2 } + fadeOut(),
        ) {
            val seg = state.skipPrompt
            Surface(onClick = { manager.skipPrompted() }, shape = RoundedCornerShape(8.dp), color = Color.Black.copy(alpha = 0.72f), contentColor = Color.White) {
                Row(Modifier.padding(start = 12.dp, end = 8.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(8.dp).clip(CircleShape).background(Color(seg?.category?.color ?: 0xFF00D400)))
                    Spacer(Modifier.width(8.dp))
                    Text(if (seg?.isHighlight == true) "Skip to highlight" else "Skip ${seg?.category?.label?.lowercase() ?: "segment"}", fontSize = 14.sp, fontWeight = FontWeight.Medium)
                    Icon(Icons.Rounded.KeyboardDoubleArrowRight, null, Modifier.size(20.dp))
                }
            }
        }

        // Error overlay.
        state.error?.let { err ->
            Column(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.85f)).padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
                Text(err, color = Color.White, style = MaterialTheme.typography.bodyMedium, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
                Spacer(Modifier.height(12.dp))
                TextButton(onClick = { manager.retry() }) { Text("Retry", color = Color.White, fontWeight = FontWeight.SemiBold) }
            }
        }
    }
}

@Composable
private fun SeekRipple(seconds: Int, forward: Boolean) {
    val shape = if (forward) RoundedCornerShape(topStartPercent = 100, bottomStartPercent = 100) else RoundedCornerShape(topEndPercent = 100, bottomEndPercent = 100)
    Box(Modifier.fillMaxSize().clip(shape).background(Color.White.copy(alpha = 0.14f)), contentAlignment = Alignment.Center) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Chevrons(forward)
            Spacer(Modifier.height(4.dp))
            Text("$seconds seconds", color = Color.White, fontSize = 13.sp, fontWeight = FontWeight.Medium)
        }
    }
}

/** Three chevrons that light up in sequence, pointing the way of the seek. */
@Composable
private fun Chevrons(forward: Boolean) {
    var phase by remember { mutableIntStateOf(0) }
    LaunchedEffect(Unit) { while (true) { delay(160); phase = (phase + 1) % 4 } }
    Row {
        for (i in 0 until 3) {
            val idx = if (forward) i else 2 - i
            val a = if (idx == phase || idx == phase - 1) 1f else 0.35f
            Icon(
                if (forward) Icons.Filled.PlayArrow else Icons.Filled.PlayArrow, null,
                tint = Color.White.copy(alpha = a),
                modifier = Modifier.size(18.dp).graphicsLayer { scaleX = if (forward) 1f else -1f },
            )
        }
    }
}


@Composable
private fun CircleButton(icon: ImageVector, desc: String, size: androidx.compose.ui.unit.Dp, enabled: Boolean = true, onClick: () -> Unit) {
    Box(
        Modifier.size(size).clip(CircleShape).background(ControlBg).clickable(enabled = enabled, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) { Icon(icon, desc, tint = Color.White.copy(alpha = if (enabled) 1f else 0.4f), modifier = Modifier.size(size * 0.62f)) }
}

@Composable
private fun Pill(content: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit) {
    Row(
        Modifier.clip(RoundedCornerShape(20.dp)).background(Color.Black.copy(alpha = 0.65f)).padding(horizontal = 14.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        content = content,
    )
}

private fun currentBrightness(context: Context): Float {
    val activity = context as? Activity ?: return 0.5f
    val b = activity.window.attributes.screenBrightness
    if (b >= 0) return b
    return runCatching {
        android.provider.Settings.System.getInt(context.contentResolver, android.provider.Settings.System.SCREEN_BRIGHTNESS) / 255f
    }.getOrDefault(0.5f)
}

private fun setBrightness(context: Context, value: Float) {
    val activity = context as? Activity ?: return
    val lp = activity.window.attributes
    lp.screenBrightness = value
    activity.window.attributes = lp
}

