package com.streamtube.app.ui.screens.account

import android.annotation.SuppressLint
import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import android.view.WindowManager
import android.webkit.CookieManager
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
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
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import com.streamtube.app.data.account.AccountRepository
import com.streamtube.app.data.account.WebChannel
import com.streamtube.app.data.innertube.InnerTube
import com.streamtube.app.ui.LocalContainer
import com.streamtube.app.ui.components.Avatar
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Pages the sign-in may show. Everything else opens in the user's browser instead. */
internal fun isSignInHost(url: Uri?): Boolean {
    if (url == null || url.scheme != "https") return false
    val host = url.host?.lowercase() ?: return false
    return host == "accounts.google.com" || host == "myaccount.google.com" || host == "consent.google.com" ||
        Regex("""accounts\.google\.[a-z]{2,3}(\.[a-z]{2})?""").matches(host) ||
        host == "youtube.com" || host.endsWith(".youtube.com") || host == "accounts.youtube.com" ||
        host == "gds.google.com"
}

private val LANDING_HOSTS = setOf("youtube.com", "www.youtube.com", "m.youtube.com")
private val NON_LANDING_PATH_PREFIXES = listOf(
    "/signin",
    "/channel_switcher",
    "/account_switcher",
    "/select_site",
    "/accounts",
    "/logout",
    "/signout",
)

/** True only once the WebView reaches an actual YouTube page rather than an auth/switcher hop. */
internal fun isYouTubeLandingPage(url: Uri?): Boolean {
    if (url == null || url.scheme != "https") return false
    val host = url.host?.lowercase() ?: return false
    if (host !in LANDING_HOSTS) return false
    val path = url.encodedPath?.lowercase().orEmpty()
    return NON_LANDING_PATH_PREFIXES.none { prefix -> path == prefix || path.startsWith("$prefix/") }
}

internal data class YtCfgProbe(val pageId: String?, val sessionIndex: Int)

private const val YTCFG_PROBE_JS =
    "(function(){try{" +
        "if(!window.ytcfg||ytcfg.get('LOGGED_IN')!==true)return 'NOT_LOGGED_IN';" +
        "var p=ytcfg.get('DELEGATED_SESSION_ID')||'';" +
        "var s=ytcfg.get('SESSION_INDEX');" +
        "return 'OK|'+p+'|'+(s===undefined||s===null?'0':String(s));" +
        "}catch(e){return 'NOT_LOGGED_IN';}})()"

internal fun parseYtCfgProbe(raw: String?): YtCfgProbe? {
    val unquoted = raw?.trim()?.removeSurrounding("\"") ?: return null
    if (!unquoted.startsWith("OK|")) return null
    val parts = unquoted.split('|')
    val rawPageId = parts.getOrNull(1).orEmpty()
    val pageId = rawPageId.takeIf { InnerTube.isValidPageId(it) }
    val sessionIndex = parts.getOrNull(2)?.toIntOrNull()?.coerceAtLeast(0) ?: 0
    return YtCfgProbe(pageId = pageId, sessionIndex = sessionIndex)
}

internal fun channelSubtitle(ch: WebChannel): String {
    val primary = ch.handle ?: if (!ch.hasChannel) "No channel" else ch.byline
    val role = if (ch.isBrandAccount) "Brand account" else "Main account"
    return listOfNotNull(primary?.trim()?.takeIf { it.isNotEmpty() && !it.equals(role, ignoreCase = true) }, role)
        .joinToString(" · ")
}

private data class PendingChannelPick(
    val cookies: Map<String, String>,
    val sessionIndex: Int,
    val channels: List<WebChannel>,
)

private const val SIGN_IN_URL = "https://accounts.google.com/ServiceLogin?service=youtube&uilel=3&passive=true" +
    "&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26app%3Ddesktop%26next%3Dhttps%253A%252F%252Fwww.youtube.com%252F"
private const val CHANNEL_SWITCHER_URL = "https://www.youtube.com/channel_switcher"

private fun Context.activity(): Activity? = when (this) {
    is Activity -> this
    is ContextWrapper -> baseContext.activity()
    else -> null
}

/** Removes everything the sign-in page left in the app's WebView storage. */
internal fun wipeWebViewData(webView: WebView?) {
    CookieManager.getInstance().apply { removeAllCookies(null); flush() }
    WebStorage.getInstance().deleteAllData()
    webView?.apply { clearCache(true); clearHistory(); clearFormData() }
}

internal fun parseCookies(header: String?): Map<String, String> =
    header.orEmpty().split(';').mapNotNull { part ->
        val i = part.indexOf('=')
        if (i <= 0) null else part.substring(0, i).trim() to part.substring(i + 1).trim()
    }.toMap()

@Composable
internal fun ChannelPickerContent(
    channels: List<WebChannel>,
    error: String?,
    onSelect: (WebChannel) -> Unit,
    onSwitchOnWeb: (() -> Unit)? = null,
) {
    Column(
        Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background).verticalScroll(rememberScrollState()).navigationBarsPadding().padding(horizontal = 20.dp, vertical = 16.dp),
    ) {
        Text(
            "Choose which YouTube channel or brand account to sign in with.",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        if (!error.isNullOrBlank()) {
            Spacer(Modifier.height(12.dp))
            Text(error, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.error)
        }
        Spacer(Modifier.height(16.dp))
        channels.forEachIndexed { index, ch ->
            Row(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).clickable { onSelect(ch) }.padding(horizontal = 12.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Avatar(ch.avatar, 44.dp)
                Spacer(Modifier.width(14.dp))
                Column(Modifier.weight(1f)) {
                    Text(ch.name, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(
                        channelSubtitle(ch),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            if (index < channels.lastIndex) {
                HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.5f))
            }
        }
        if (onSwitchOnWeb != null) {
            Spacer(Modifier.height(16.dp))
            TextButton(onClick = onSwitchOnWeb, modifier = Modifier.align(Alignment.CenterHorizontally)) {
                Text("Switch on youtube.com instead")
            }
        }
    }
}

/**
 * Google's sign-in page in a WebView, for the browser session (comments). Once YouTube shows the
 * signed-in page, its cookies are checked for brand accounts so the user can choose a channel,
 * then handed to [AccountRepository.connectWeb] and the WebView's own copy is deleted.
 */
@SuppressLint("SetJavaScriptEnabled")
@Composable
fun WebSignInScreen(onDone: (String?) -> Unit) {
    val c = LocalContainer.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var progress by remember { mutableFloatStateOf(0f) }
    var host by remember { mutableStateOf("accounts.google.com") }
    var checking by remember { mutableStateOf(false) }
    var finishing by remember { mutableStateOf(false) }
    var pendingPick by remember { mutableStateOf<PendingChannelPick?>(null) }
    var pickError by remember { mutableStateOf<String?>(null) }
    var manualMode by remember { mutableStateOf(false) }
    var webView by remember { mutableStateOf<WebView?>(null) }

    // Keep the password page out of screenshots and the recent-apps preview.
    DisposableEffect(Unit) {
        val window = context.activity()?.window
        window?.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        onDispose {
            window?.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
            wipeWebViewData(webView)
            webView?.destroy()
        }
    }
    BackHandler {
        if (checking || finishing) return@BackHandler
        val w = webView
        when {
            pendingPick != null -> onDone(null)
            w != null && w.canGoBack() -> w.goBack()
            else -> onDone(null)
        }
    }

    fun readYouTubeCookies(): Map<String, String> {
        val cm = CookieManager.getInstance()
        cm.flush()
        return parseCookies(cm.getCookie("https://www.youtube.com"))
    }

    fun connectSelected(
        view: WebView?,
        cookies: Map<String, String>,
        pageId: String?,
        sessionIndex: Int,
        fallback: WebChannel? = null,
        fromPicker: Boolean = false,
    ) {
        finishing = true
        checking = false
        pickError = null
        scope.launch {
            val result = runCatching { c.account.connectWeb(cookies, pageId, sessionIndex, fallback) }
            result.fold(
                onSuccess = {
                    wipeWebViewData(view)
                    onDone("Connected as ${it.name}")
                },
                onFailure = { e ->
                    if (fromPicker) {
                        finishing = false
                        pickError = e.message ?: "Couldn't connect"
                    } else {
                        wipeWebViewData(view)
                        onDone(e.message ?: "Couldn't connect")
                    }
                },
            )
        }
    }

    fun capture(view: WebView, allowRetry: Boolean = true, forceManual: Boolean = false) {
        if (!forceManual && (checking || finishing || pendingPick != null || manualMode)) return
        if (forceManual && (checking || finishing)) return
        val cookies = readYouTubeCookies()
        if (!AccountRepository.hasLogin(cookies)) return
        // Read delegated brand session id and Google account slot from ytcfg.
        view.evaluateJavascript(YTCFG_PROBE_JS) { raw ->
            val probe = parseYtCfgProbe(raw)
            val resolvedProbe = when {
                probe != null -> probe
                !forceManual && allowRetry && cookies.containsKey("LOGIN_INFO") -> {
                    scope.launch {
                        delay(800)
                        val stillLanding = isYouTubeLandingPage(view.url?.let(Uri::parse))
                        if (stillLanding) capture(view, allowRetry = false)
                    }
                    return@evaluateJavascript
                }
                !forceManual && !allowRetry && cookies.containsKey("LOGIN_INFO") && isYouTubeLandingPage(view.url?.let(Uri::parse)) ->
                    YtCfgProbe(pageId = null, sessionIndex = 0)
                forceManual -> YtCfgProbe(pageId = null, sessionIndex = 0)
                else -> return@evaluateJavascript
            }

            if (resolvedProbe.pageId != null || forceManual) {
                connectSelected(view, cookies, resolvedProbe.pageId, resolvedProbe.sessionIndex)
                return@evaluateJavascript
            }

            checking = true
            scope.launch {
                val channels = runCatching { c.account.listWebChannels(cookies, resolvedProbe.sessionIndex) }.getOrDefault(emptyList())
                when {
                    channels.size > 1 || (channels.size == 1 && channels[0].pageId != null) -> {
                        checking = false
                        pendingPick = PendingChannelPick(cookies, resolvedProbe.sessionIndex, channels)
                    }
                    channels.size == 1 -> connectSelected(view, cookies, channels[0].pageId, resolvedProbe.sessionIndex, fallback = channels[0])
                    else -> connectSelected(view, cookies, null, resolvedProbe.sessionIndex)
                }
            }
        }
    }

    Column(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background).statusBarsPadding()) {
        Row(Modifier.fillMaxWidth().height(56.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = { onDone(null) }) { Icon(Icons.Filled.Close, "Cancel") }
            Column(Modifier.weight(1f)) {
                Text(
                    if (pendingPick != null) "Choose a channel" else "Sign in to YouTube",
                    style = MaterialTheme.typography.titleMedium,
                    maxLines = 1,
                )
                if (pendingPick != null) {
                    Text(
                        "Pick which YouTube channel to use",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                } else {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        Icon(Icons.Filled.Lock, null, Modifier.size(12.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
                        Text(host, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
            if (manualMode && pendingPick == null && !checking && !finishing) {
                TextButton(onClick = { webView?.let { capture(it, allowRetry = false, forceManual = true) } }) {
                    Text("Connect")
                }
            } else {
                Spacer(Modifier.width(12.dp))
            }
        }
        AnimatedVisibility(pendingPick == null && progress in 0.01f..0.99f, enter = fadeIn(), exit = fadeOut()) {
            LinearProgressIndicator(progress = { progress }, Modifier.fillMaxWidth())
        }
        Box(Modifier.fillMaxSize()) {
            AndroidView(
                factory = { ctx ->
                    wipeWebViewData(null)
                    WebView(ctx).apply {
                        settings.apply {
                            javaScriptEnabled = true
                            domStorageEnabled = true
                            allowFileAccess = false
                            allowContentAccess = false
                            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
                            setSupportMultipleWindows(false)
                            javaScriptCanOpenWindowsAutomatically = false
                            setGeolocationEnabled(false)
                            // Google turns embedded browsers away by their "wv" marker; the page is
                            // otherwise the same Chrome engine.
                            userAgentString = userAgentString.replace("; wv", "")
                        }
                        CookieManager.getInstance().setAcceptCookie(true)
                        // Ephemeral WebView is wiped on finish/dispose; cross-origin auth & switcher need cookies.
                        CookieManager.getInstance().setAcceptThirdPartyCookies(this, true)
                        webViewClient = object : WebViewClient() {
                            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                                val url = request.url
                                if (isSignInHost(url)) return false
                                // Help links and the like: the user's own browser, never this page.
                                if (url.scheme == "https" || url.scheme == "http") {
                                    runCatching { ctx.startActivity(Intent(Intent.ACTION_VIEW, url).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
                                }
                                return true
                            }

                            override fun onPageStarted(view: WebView, url: String?, favicon: Bitmap?) {
                                host = url?.let { Uri.parse(it).host }.orEmpty()
                            }

                            override fun onPageFinished(view: WebView, url: String?) {
                                if (!manualMode && isYouTubeLandingPage(url?.let(Uri::parse))) capture(view)
                            }
                        }
                        webChromeClient = object : android.webkit.WebChromeClient() {
                            override fun onProgressChanged(view: WebView, newProgress: Int) { progress = newProgress / 100f }
                        }
                        loadUrl(SIGN_IN_URL)
                        webView = this
                    }
                },
                modifier = Modifier.fillMaxSize(),
            )
            pendingPick?.let { pick ->
                ChannelPickerContent(
                    channels = pick.channels,
                    error = pickError,
                    onSelect = { ch ->
                        connectSelected(webView, pick.cookies, ch.pageId, pick.sessionIndex, fallback = ch, fromPicker = true)
                    },
                    onSwitchOnWeb = {
                        pendingPick = null
                        pickError = null
                        manualMode = true
                        webView?.loadUrl(CHANNEL_SWITCHER_URL)
                    },
                )
            }
            if (checking || finishing) {
                Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background), contentAlignment = Alignment.Center) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        CircularProgressIndicator()
                        Spacer(Modifier.height(16.dp))
                        Text(
                            if (finishing) "Connecting your account…" else "Checking your channels…",
                            style = MaterialTheme.typography.bodyLarge,
                        )
                    }
                }
            }
        }
    }
}
