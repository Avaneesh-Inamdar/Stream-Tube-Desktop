package com.streamtube.app.ui.screens.account

import com.streamtube.app.R as AppR
import com.streamtube.app.appText

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Logout
import androidx.compose.material.icons.automirrored.outlined.OpenInNew
import androidx.compose.material.icons.outlined.AccountCircle
import androidx.compose.material.icons.outlined.CloudSync
import androidx.compose.material.icons.outlined.ContentCopy
import androidx.compose.material.icons.outlined.Language
import androidx.compose.material.icons.outlined.Lock
import androidx.compose.material.icons.outlined.Tv
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import com.streamtube.app.ui.components.Spinner
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.streamtube.app.data.account.AccountInfo
import com.streamtube.app.data.account.DeviceCode
import com.streamtube.app.data.account.PollResult
import com.streamtube.app.data.account.TvSignInException
import com.streamtube.app.ui.LocalActions
import com.streamtube.app.ui.LocalContainer
import com.streamtube.app.ui.components.AppLogo
import com.streamtube.app.ui.components.Avatar
import com.streamtube.app.ui.components.BackTopBar
import com.streamtube.app.ui.describe
import com.streamtube.app.ui.theme.StreamTubeTheme
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Sign in, see which sign-ins are active, and sign out. */
@Composable
fun AccountScreen(onWebSignIn: () -> Unit) {
    val c = LocalContainer.current
    val actions = LocalActions.current
    val scope = rememberCoroutineScope()
    val web by c.account.web.collectAsState()
    val tv by c.account.tv.collectAsState()
    var code by remember { mutableStateOf<DeviceCode?>(null) }
    var busy by remember { mutableStateOf(false) }
    var confirmSignOut by remember { mutableStateOf(false) }

    fun startCode() {
        if (busy) return
        busy = true
        scope.launch {
            try { code = c.account.startTvSignIn() } catch (e: Exception) { actions.toast(describe(e)) }
            busy = false
        }
    }

    Column(Modifier.fillMaxSize()) {
        BackTopBar(appText(AppR.string.ui_account))
        AnimatedContent(
            targetState = when { code != null -> 2; web != null || tv != null -> 1; else -> 0 },
            transitionSpec = { fadeIn() togetherWith fadeOut() }, label = "account",
        ) { page ->
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).navigationBarsPadding()) {
                when (page) {
                    2 -> code?.let { dc ->
                        CodeSignIn(dc, onCancel = { code = null }, onApproved = { a ->
                            code = null
                            actions.toast(appText(AppR.string.ui_signed_in_as_1, a.name))
                        }, onRestart = { code = null; startCode() })
                    }
                    1 -> SignedIn(
                        web, tv,
                        onWebSignIn = onWebSignIn, onCode = ::startCode, busy = busy,
                        onImport = { scope.launch { if (c.accountSync.sync() == null) actions.toast(appText(AppR.string.ui_not_signed_in)) } },
                        onDisconnectWeb = { scope.launch { c.account.disconnectWeb(); actions.toast(appText(AppR.string.ui_google_session_removed)) } },
                        onSignOutTv = { scope.launch { c.account.signOutTv(); actions.toast(appText(AppR.string.ui_signed_out)) } },
                        onSignOutAll = { confirmSignOut = true },
                    )
                    else -> SignedOut(onWebSignIn, ::startCode, busy)
                }
            }
        }
    }
    if (confirmSignOut) {
        AlertDialog(
            onDismissRequest = { confirmSignOut = false },
            title = { Text(appText(AppR.string.ui_sign_out_2)) },
            text = { Text(appText(AppR.string.ui_stream_tube_forgets_your_account_on_this_device)) },
            confirmButton = {
                TextButton(onClick = {
                    confirmSignOut = false
                    scope.launch { c.account.disconnectWeb(); c.account.signOutTv(); actions.toast(appText(AppR.string.ui_signed_out)) }
                }) { Text(appText(AppR.string.ui_sign_out)) }
            },
            dismissButton = { TextButton(onClick = { confirmSignOut = false }) { Text(appText(AppR.string.ui_cancel)) } },
        )
    }
}

@Composable
private fun SignedOut(onWebSignIn: () -> Unit, onCode: () -> Unit, busy: Boolean) {
    Column(Modifier.fillMaxWidth().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Spacer(Modifier.height(24.dp))
        Box(Modifier.size(88.dp).clip(CircleShape).background(MaterialTheme.colorScheme.primary.copy(alpha = 0.12f)), contentAlignment = Alignment.Center) {
            Icon(Icons.Outlined.AccountCircle, null, Modifier.size(52.dp), tint = MaterialTheme.colorScheme.primary)
        }
        Spacer(Modifier.height(20.dp))
        AppLogo()
        Spacer(Modifier.height(8.dp))
        Text(
            appText(AppR.string.ui_sign_in_to_like_and_dislike_subscribe_comment),
            style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(28.dp))
        Button(onClick = onWebSignIn, modifier = Modifier.fillMaxWidth().height(48.dp), shape = RoundedCornerShape(24.dp)) {
            Icon(Icons.Outlined.Language, null, Modifier.size(20.dp)); Spacer(Modifier.width(10.dp)); Text(appText(AppR.string.ui_sign_in_with_google))
        }
        Spacer(Modifier.height(10.dp))
        OutlinedButton(onClick = onCode, enabled = !busy, modifier = Modifier.fillMaxWidth().height(48.dp), shape = RoundedCornerShape(24.dp)) {
            if (busy) Spinner(Modifier.size(18.dp), strokeWidth = 2.dp) else Icon(Icons.Outlined.Tv, null, Modifier.size(20.dp))
            Spacer(Modifier.width(10.dp)); Text(appText(AppR.string.ui_sign_in_with_a_code))
        }
        Spacer(Modifier.height(28.dp))
        PrivacyNote()
    }
}

@Composable
private fun PrivacyNote() {
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(StreamTubeTheme.extra.chip).padding(14.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Icon(Icons.Outlined.Lock, null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.width(12.dp))
        Text(
            appText(AppR.string.ui_you_type_your_password_only_on_google_s) +
                appText(AppR.string.ui_is_never_backed_up_or_shared_and_is),
            style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

@Composable
private fun CodeSignIn(dc: DeviceCode, onCancel: () -> Unit, onApproved: (AccountInfo) -> Unit, onRestart: () -> Unit) {
    val c = LocalContainer.current
    val actions = LocalActions.current
    val context = LocalContext.current
    var error by remember(dc) { mutableStateOf<String?>(null) }
    var left by remember(dc) { mutableFloatStateOf(1f) }

    // Polls at the interval Google asks for, slowing down when told to; gives up when the code expires.
    LaunchedEffect(dc) {
        val started = System.currentTimeMillis()
        var interval = dc.intervalSec * 1000L
        while (true) {
            delay(interval)
            val elapsed = System.currentTimeMillis() - started
            left = (1f - elapsed / (dc.expiresInSec * 1000f)).coerceAtLeast(0f)
            if (left <= 0f) { error = appText(AppR.string.ui_the_code_expired); break }
            try {
                when (val r = c.account.pollTvSignIn(dc)) {
                    PollResult.Pending -> Unit
                    PollResult.SlowDown -> interval += 5000
                    is PollResult.Approved -> { onApproved(r.account); break }
                }
            } catch (e: java.io.IOException) {
                // A dropped connection is retried; Google's own refusals end the attempt.
                if (e is TvSignInException) { error = e.message; break }
            }
        }
    }

    Column(Modifier.fillMaxWidth().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Text(appText(AppR.string.ui_sign_in_with_a_code), style = MaterialTheme.typography.headlineSmall)
        Spacer(Modifier.height(8.dp))
        Text(
            appText(AppR.string.ui_on_your_phone_or_computer_go_to_youtube),
            style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(24.dp))
        Box(
            Modifier.clip(RoundedCornerShape(16.dp)).border(1.dp, MaterialTheme.colorScheme.outlineVariant, RoundedCornerShape(16.dp))
                .clickable { copy(context, dc.userCode); actions.toast(appText(AppR.string.ui_code_copied)) }.padding(horizontal = 28.dp, vertical = 18.dp),
        ) {
            Text(dc.userCode, fontFamily = FontFamily.Monospace, fontSize = 30.sp, fontWeight = FontWeight.Bold, letterSpacing = 3.sp)
        }
        Spacer(Modifier.height(12.dp))
        LinearProgressIndicator(progress = { left }, modifier = Modifier.width(180.dp).clip(CircleShape))
        Spacer(Modifier.height(24.dp))
        Button(onClick = { copy(context, dc.userCode); actions.openUrl(dc.activateUrl) }, modifier = Modifier.fillMaxWidth().height(48.dp), shape = RoundedCornerShape(24.dp)) {
            Icon(Icons.AutoMirrored.Outlined.OpenInNew, null, Modifier.size(20.dp)); Spacer(Modifier.width(10.dp)); Text(appText(AppR.string.ui_open_youtube_com_activate))
        }
        Spacer(Modifier.height(10.dp))
        OutlinedButton(onClick = { copy(context, dc.userCode); actions.toast(appText(AppR.string.ui_code_copied)) }, modifier = Modifier.fillMaxWidth().height(48.dp), shape = RoundedCornerShape(24.dp)) {
            Icon(Icons.Outlined.ContentCopy, null, Modifier.size(20.dp)); Spacer(Modifier.width(10.dp)); Text(appText(AppR.string.ui_copy_code))
        }
        Spacer(Modifier.height(24.dp))
        if (error == null) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Spinner(Modifier.size(16.dp), strokeWidth = 2.dp)
                Spacer(Modifier.width(10.dp))
                Text(appText(AppR.string.ui_waiting_for_you_to_approve), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        } else {
            Text(error!!, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
            TextButton(onClick = onRestart) { Text(appText(AppR.string.ui_get_a_new_code)) }
        }
        TextButton(onClick = onCancel) { Text(appText(AppR.string.ui_cancel)) }
    }
}

private fun copy(context: Context, text: String) {
    // The code alone is useless without the user's approval, so the clipboard is fine for it.
    (context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager).setPrimaryClip(ClipData.newPlainText(appText(AppR.string.ui_code), text))
}

@Composable
private fun SignedIn(
    web: AccountInfo?, tv: AccountInfo?, onWebSignIn: () -> Unit, onCode: () -> Unit, busy: Boolean,
    onImport: () -> Unit, onDisconnectWeb: () -> Unit, onSignOutTv: () -> Unit, onSignOutAll: () -> Unit,
) {
    val main = web ?: tv ?: return
    Column(Modifier.fillMaxWidth().padding(vertical = 16.dp)) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp), verticalAlignment = Alignment.CenterVertically) {
            Avatar(main.avatar, 64.dp)
            Spacer(Modifier.width(16.dp))
            Column(Modifier.weight(1f)) {
                Text(main.name, style = MaterialTheme.typography.titleLarge, maxLines = 1)
                main.handle?.let { Text(it, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1) }
            }
        }
        Spacer(Modifier.height(20.dp))
        SessionRow(
            Icons.Outlined.Language, appText(AppR.string.ui_google_session),
            if (web != null) appText(AppR.string.ui_connected_comments_replies_and_comment_likes) else appText(AppR.string.ui_needed_to_comment_and_reply),
            action = if (web != null) appText(AppR.string.ui_remove) else appText(AppR.string.ui_sign_in), onAction = if (web != null) onDisconnectWeb else onWebSignIn,
        )
        SessionRow(
            Icons.Outlined.Tv, appText(AppR.string.ui_tv_sign_in),
            if (tv != null) appText(AppR.string.ui_connected_likes_subscriptions_and_your_home_feed) else appText(AppR.string.ui_optional_used_for_your_home_feed_and_likes),
            action = if (tv != null) appText(AppR.string.ui_sign_out) else if (busy) "…" else appText(AppR.string.ui_add), onAction = if (tv != null) onSignOutTv else onCode,
        )
        SessionRow(Icons.Outlined.CloudSync, appText(AppR.string.ui_sync_account), appText(AppR.string.ui_bring_in_subscriptions_watch_history_and_searches), action = appText(AppR.string.ui_sync), onAction = onImport)
        Spacer(Modifier.height(12.dp))
        Box(Modifier.padding(horizontal = 20.dp)) { PrivacyNote() }
        Spacer(Modifier.height(12.dp))
        TextButton(onClick = onSignOutAll, modifier = Modifier.padding(horizontal = 12.dp)) {
            Icon(Icons.AutoMirrored.Outlined.Logout, null, Modifier.size(20.dp), tint = MaterialTheme.colorScheme.error)
            Spacer(Modifier.width(10.dp)); Text(appText(AppR.string.ui_sign_out), color = MaterialTheme.colorScheme.error)
        }
    }
}

@Composable
private fun SessionRow(icon: ImageVector, title: String, summary: String, action: String, onAction: () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
        Icon(icon, null, Modifier.size(24.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleMedium)
            Text(summary, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        TextButton(onClick = onAction) { Text(action) }
    }
}

