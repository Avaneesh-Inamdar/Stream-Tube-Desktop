package com.streamtube.app.ui.screens.settings

import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.material3.ButtonDefaults
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Label
import androidx.compose.material.icons.outlined.Contrast
import androidx.compose.material.icons.outlined.DarkMode
import androidx.compose.material.icons.outlined.GridView
import androidx.compose.material.icons.outlined.Home
import androidx.compose.material.icons.outlined.RoundedCorner
import androidx.compose.material.icons.outlined.Wallpaper
import androidx.compose.material.icons.outlined.AccountCircle
import androidx.compose.material.icons.automirrored.outlined.ArrowForward
import androidx.compose.material.icons.outlined.Block
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.ClosedCaption
import androidx.compose.material.icons.outlined.ContentCopy
import androidx.compose.material.icons.outlined.DeleteOutline
import androidx.compose.material.icons.outlined.Download
import androidx.compose.material.icons.outlined.FileDownload
import androidx.compose.material.icons.outlined.FileUpload
import androidx.compose.material.icons.outlined.Info
import androidx.compose.material.icons.outlined.Lan
import androidx.compose.material.icons.outlined.Public
import androidx.compose.material.icons.outlined.Translate
import androidx.compose.material.icons.outlined.Palette
import androidx.compose.material.icons.outlined.PlayCircle
import androidx.compose.material.icons.outlined.PrivacyTip
import androidx.compose.material.icons.outlined.Refresh
import androidx.compose.material.icons.outlined.RestartAlt
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.outlined.SwipeVertical
import androidx.compose.material.icons.outlined.ThumbDown
import androidx.compose.material.icons.outlined.Title
import androidx.compose.material.icons.outlined.Tune
import androidx.compose.material.icons.outlined.Visibility
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.InputChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.unit.dp
import androidx.datastore.preferences.core.Preferences
import com.streamtube.app.AppContainer
import com.streamtube.app.R
import com.streamtube.app.BuildConfig
import com.streamtube.app.data.backup.FullBackup
import com.streamtube.app.data.backup.SubscriptionFormats
import com.streamtube.app.data.prefs.AppSettings
import com.streamtube.app.data.prefs.K
import com.streamtube.app.data.prefs.SbCategory
import com.streamtube.app.data.prefs.SegmentAction
import com.streamtube.app.data.services.SponsorBlock
import com.streamtube.app.ui.AppActions
import com.streamtube.app.ui.LocalActions
import com.streamtube.app.ui.LocalContainer
import com.streamtube.app.ui.LocalSettings
import com.streamtube.app.ui.components.AppLogo
import com.streamtube.app.ui.components.BackTopBar
import com.streamtube.app.ui.components.StateMessage
import com.streamtube.app.ui.theme.StreamTubeTheme
import androidx.compose.ui.platform.LocalResources
import com.streamtube.app.util.Format
import com.streamtube.app.util.speed
import java.util.Locale
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

data class SettingsCategory(val key: String, val title: String, val summary: String, val icon: ImageVector)

private fun settingsCategories(context: Context) = listOf(
    SettingsCategory("general", context.getString(R.string.settings_category_general), context.getString(R.string.settings_category_general_summary), Icons.Outlined.Palette),
    SettingsCategory("content", context.getString(R.string.settings_category_content), context.getString(R.string.settings_category_content_summary), Icons.Outlined.Visibility),
    SettingsCategory("player", context.getString(R.string.settings_category_player), context.getString(R.string.settings_category_player_summary), Icons.Outlined.PlayCircle),
    SettingsCategory("gestures", context.getString(R.string.settings_category_gestures), context.getString(R.string.settings_category_gestures_summary), Icons.Outlined.SwipeVertical),
    SettingsCategory("captions", context.getString(R.string.settings_category_captions), context.getString(R.string.settings_category_captions_summary), Icons.Outlined.ClosedCaption),
    SettingsCategory("shorts", context.getString(R.string.settings_category_shorts), context.getString(R.string.settings_category_shorts_summary), com.streamtube.app.ui.icons.AppIcons.ShortsOutlined),
    SettingsCategory("sponsorblock", context.getString(R.string.settings_category_sponsorblock), context.getString(R.string.settings_category_sponsorblock_summary), Icons.Outlined.Block),
    SettingsCategory("ryd", context.getString(R.string.settings_category_ryd), context.getString(R.string.settings_category_ryd_summary), Icons.Outlined.ThumbDown),
    SettingsCategory("dearrow", context.getString(R.string.settings_category_dearrow), context.getString(R.string.settings_category_dearrow_summary), Icons.Outlined.Title),
    SettingsCategory("downloads", context.getString(R.string.settings_category_downloads), context.getString(R.string.settings_category_downloads_summary), Icons.Outlined.Download),
    SettingsCategory("privacy", context.getString(R.string.settings_category_privacy), context.getString(R.string.settings_category_privacy_summary), Icons.Outlined.PrivacyTip),
    SettingsCategory("backup", context.getString(R.string.settings_category_backup), context.getString(R.string.settings_category_backup_summary), Icons.Outlined.FileUpload),
    SettingsCategory("network", context.getString(R.string.settings_category_network), context.getString(R.string.settings_category_network_summary), Icons.Outlined.Lan),
    SettingsCategory("about", context.getString(R.string.settings_category_about), context.getString(R.string.settings_category_about_summary), Icons.Outlined.Info),
)

private val ACCENTS = listOf(
    0xFFFF0033 to R.string.settings_accent_red,
    0xFF3EA6FF to R.string.settings_accent_blue,
    0xFF2BA640 to R.string.settings_accent_green,
    0xFFFFA000 to R.string.settings_accent_amber,
    0xFFAB47BC to R.string.settings_accent_purple,
    0xFF00BFA5 to R.string.settings_accent_teal,
    0xFFF0307E to R.string.settings_accent_pink,
)

private val QUALITIES = listOf(0 to "Auto", 2160 to "2160p (4K)", 1440 to "1440p", 1080 to "1080p", 720 to "720p", 480 to "480p", 360 to "360p", 240 to "240p", 144 to "144p")
private val DL_QUALITIES = listOf(2160 to "2160p (4K)", 1440 to "1440p", 1080 to "1080p", 720 to "720p", 480 to "480p", 360 to "360p")
private val LANGUAGES = listOf(
    "" to "", "en" to "English", "es" to "Español", "fr" to "Français", "de" to "Deutsch", "it" to "Italiano",
    "pt" to "Português", "ru" to "Русский", "uk" to "Українська", "pl" to "Polski", "nl" to "Nederlands", "tr" to "Türkçe",
    "ar" to "العربية", "hi" to "हिन्दी", "ja" to "日本語", "ko" to "한국어", "zh-CN" to "中文 (简体)", "zh-TW" to "中文 (繁體)",
    "id" to "Bahasa Indonesia", "vi" to "Tiếng Việt", "th" to "ไทย",
)
private val REGION_CODES = listOf(
    "", "US", "GB", "IN", "CA", "AU", "DE", "FR", "ES", "IT", "NL", "PL", "SE", "BR", "MX",
    "AR", "JP", "KR", "TW", "RU", "UA", "TR", "ID", "PH", "VN", "TH", "EG", "SA", "ZA", "NG",
)

/** What a settings page needs to change things. */
class SettingsEnv(
    val c: AppContainer,
    val actions: AppActions,
    val scope: CoroutineScope,
    val context: Context,
    val pickImport: () -> Unit,
    val pickRestore: () -> Unit,
    val export: (ExportKind) -> Unit,
) {
    fun <T> set(key: Preferences.Key<T>, value: T) { scope.launch { c.settings.set(key, value) } }
    fun copy(label: String, text: String) {
        val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        cm.setPrimaryClip(ClipData.newPlainText(label, text))
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) actions.toast("$label copied")
    }
}

enum class ExportKind(val fileName: String, val mime: String) {
    NewPipe("newpipe_subscriptions.json", "application/json"),
    Opml("subscriptions.opml", "text/x-opml"),
    Takeout("subscriptions.csv", "text/csv"),
    Full("streamtube_backup.json", "application/json"),
}

private fun qualityIndex(list: List<Pair<Int, String>>, v: Int) = list.indexOfFirst { it.first == v }.coerceAtLeast(0)
private fun <T> idx(list: List<Pair<T, *>>, v: T) = list.indexOfFirst { it.first == v }.coerceAtLeast(0)

/** Settings items of one category, built from the current settings. */
fun categoryItems(key: String, s: AppSettings, env: SettingsEnv): List<PrefItem> = when (key) {
    "general" -> generalItems(s, env)
    "content" -> contentItems(s, env)
    "player" -> playerItems(s, env)
    "gestures" -> gestureItems(s, env)
    "captions" -> captionItems(s, env)
    "shorts" -> shortsItems(s, env)
    "sponsorblock" -> sponsorBlockItems(s, env)
    "ryd" -> rydItems(s, env)
    "dearrow" -> deArrowItems(s, env)
    "downloads" -> downloadItems(s, env)
    "privacy" -> privacyItems(s, env)
    "backup" -> backupItems(env)
    "network" -> networkItems(s, env)
    "about" -> aboutItems(s, env)
    else -> emptyList()
}

private fun generalItems(s: AppSettings, e: SettingsEnv): List<PrefItem> {
    val context = e.context
    val appLocale = context.resources.configuration.locales[0]
    val themes = listOf("system" to R.string.settings_theme_system, "light" to R.string.settings_theme_light, "dark" to R.string.settings_theme_dark)
    val starts = listOf("home" to R.string.nav_home, "shorts" to R.string.nav_shorts, "subscriptions" to R.string.nav_subs, "library" to R.string.nav_you)
    val columns = listOf(context.getString(R.string.settings_automatic)) + (1..4).map {
        context.resources.getQuantityString(R.plurals.settings_column_count, it, it)
    }
    val accents = ACCENTS.map { (color, label) -> color to context.getString(label) }
    val accentTitle = context.getString(R.string.settings_accent)
    val accentSummary = if (s.dynamicColor) context.getString(R.string.settings_accent_wallpaper)
        else accents.firstOrNull { it.first == s.accent }?.second ?: context.getString(R.string.settings_accent_custom)
    return listOf(
        PrefItem.Group(context.getString(R.string.settings_group_appearance)),
        PrefItem.Choice(
            context.getString(R.string.settings_theme), themes.map { context.getString(it.second) },
            idx(themes, s.theme), icon = Icons.Outlined.DarkMode,
        ) { e.set(K.theme, themes[it].first) },
        PrefItem.Toggle(
            context.getString(R.string.settings_amoled), context.getString(R.string.settings_amoled_on), context.getString(R.string.settings_amoled_off),
            s.amoled, enabled = s.theme != "light", icon = Icons.Outlined.Contrast,
        ) { e.set(K.amoled, it) },
        PrefItem.Toggle(
            context.getString(R.string.settings_dynamic_color), context.getString(R.string.settings_dynamic_color_on), context.getString(R.string.settings_dynamic_color_off),
            s.dynamicColor, enabled = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S, icon = Icons.Outlined.Wallpaper,
        ) { e.set(K.dynamicColor, it) },
        PrefItem.Custom(accentTitle, "$accentSummary ${accents.joinToString(" ") { it.second }}") {
            AccentPicker(accentTitle, accentSummary, accents, s.accent, enabled = !s.dynamicColor) { e.set(K.accent, it) }
        },
        PrefItem.Toggle(
            context.getString(R.string.settings_rounded), context.getString(R.string.settings_rounded_on), context.getString(R.string.settings_rounded_off),
            s.roundedThumbnails, icon = Icons.Outlined.RoundedCorner,
        ) { e.set(K.roundedThumbnails, it) },
        PrefItem.Group(context.getString(R.string.settings_group_layout)),
        PrefItem.Choice(
            context.getString(R.string.settings_start_page), starts.map { context.getString(it.second) },
            idx(starts, s.startPage), description = context.getString(R.string.settings_start_page_summary), icon = Icons.Outlined.Home,
        ) { e.set(K.startPage, starts[it].first) },
        PrefItem.Choice(
            context.getString(R.string.settings_grid_columns), columns, s.gridColumns.takeIf { it in columns.indices } ?: 0,
            description = context.getString(R.string.settings_grid_columns_summary), icon = Icons.Outlined.GridView,
        ) { e.set(K.gridColumns, it) },
        PrefItem.Toggle(
            context.getString(R.string.settings_nav_labels), context.getString(R.string.settings_nav_labels_on), context.getString(R.string.settings_nav_labels_off),
            s.showNavLabels, icon = Icons.AutoMirrored.Outlined.Label,
        ) { e.set(K.showNavLabels, it) },
        PrefItem.Group(context.getString(R.string.settings_language_group)),
        PrefItem.Action(
            context.getString(R.string.settings_app_language),
            context.getString(if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) R.string.settings_app_language_picker else R.string.settings_app_language_system),
            icon = Icons.Outlined.Translate,
            enabled = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU,
        ) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                val uri = Uri.fromParts("package", context.packageName, null)
                try {
                    context.startActivity(Intent(Settings.ACTION_APP_LOCALE_SETTINGS, uri))
                } catch (_: ActivityNotFoundException) {
                    e.actions.toast(context.getString(R.string.settings_app_language_unavailable))
                }
            }
        },
        PrefItem.Choice(
            context.getString(R.string.settings_youtube_language),
            LANGUAGES.map { (code, _) ->
                if (code.isEmpty()) context.getString(R.string.settings_device_language)
                else Locale.forLanguageTag(code).getDisplayName(appLocale)
            },
            idx(LANGUAGES, s.contentLanguage), description = context.getString(R.string.settings_youtube_language_summary),
            icon = Icons.Outlined.Translate,
        ) { e.set(K.contentLanguage, LANGUAGES[it].first) },
        PrefItem.Choice(
            context.getString(R.string.settings_region),
            REGION_CODES.map { code ->
                if (code.isEmpty()) context.getString(R.string.settings_automatic)
                else Locale.Builder().setRegion(code).build().getDisplayCountry(appLocale)
            },
            REGION_CODES.indexOf(s.region).coerceAtLeast(0), description = context.getString(R.string.settings_region_summary),
            icon = Icons.Outlined.Public,
        ) { e.set(K.region, REGION_CODES[it]) },
    )
}

private fun contentItems(s: AppSettings, e: SettingsEnv): List<PrefItem> {
    val feeds = listOf("foryou" to e.context.getString(R.string.pref_feed_foryou), "subscriptions" to e.context.getString(R.string.pref_feed_subs))
    return listOf(
        PrefItem.Group(e.context.getString(R.string.nav_home)),
        PrefItem.Choice(
            e.context.getString(R.string.pref_home_feed), feeds.map { it.second }, idx(feeds, s.homeFeed),
            optionDescriptions = listOf(e.context.getString(R.string.pref_feed_foryou_desc), e.context.getString(R.string.pref_feed_subs_desc)),
        ) { e.set(K.homeFeed, feeds[it].first) },
        PrefItem.Toggle(e.context.getString(R.string.pref_hide_explore), e.context.getString(R.string.pref_hide_explore_on), e.context.getString(R.string.pref_hide_explore_off), s.hideExplore) { e.set(K.hideExplore, it) },
        PrefItem.Group(e.context.getString(R.string.settings_group_hidden_videos)),
        PrefItem.Toggle(e.context.getString(R.string.pref_hide_shorts), e.context.getString(R.string.pref_hide_shorts_on), e.context.getString(R.string.pref_hide_shorts_off), s.hideShorts) { e.set(K.hideShorts, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_hide_shorts_nav), e.context.getString(R.string.pref_hide_shorts_nav_on), e.context.getString(R.string.pref_hide_shorts_nav_off), s.hideShortsNavButton) { e.set(K.hideShortsNavButton, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_hide_live), e.context.getString(R.string.pref_hide_live_on), e.context.getString(R.string.pref_hide_live_off), s.hideLive) { e.set(K.hideLive, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_hide_upcoming), e.context.getString(R.string.pref_hide_upcoming_on), e.context.getString(R.string.pref_hide_upcoming_off), s.hideUpcoming) { e.set(K.hideUpcoming, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_hide_watched), e.context.getString(R.string.pref_hide_watched_on), e.context.getString(R.string.pref_hide_watched_off), s.hideWatched) { e.set(K.hideWatched, it) },
        PrefItem.Group(e.context.getString(R.string.settings_group_video_details)),
        PrefItem.Toggle(e.context.getString(R.string.pref_hide_avatars), e.context.getString(R.string.pref_hide_avatars_on), e.context.getString(R.string.pref_hide_avatars_off), s.hideChannelAvatars) { e.set(K.hideChannelAvatars, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_hide_views), e.context.getString(R.string.pref_hide_views_on), e.context.getString(R.string.pref_hide_views_off), s.hideViewCounts) { e.set(K.hideViewCounts, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_hide_subs_count), e.context.getString(R.string.pref_hide_subs_count_on), e.context.getString(R.string.pref_hide_subs_count_off), s.hideSubscriberCounts) { e.set(K.hideSubscriberCounts, it) },
        PrefItem.Group(e.context.getString(R.string.settings_group_watch_page)),
        PrefItem.Toggle(e.context.getString(R.string.pref_hide_comments), e.context.getString(R.string.pref_hide_comments_on), e.context.getString(R.string.pref_hide_comments_off), s.hideComments) { e.set(K.hideComments, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_hide_related), e.context.getString(R.string.pref_hide_related_on), e.context.getString(R.string.pref_hide_related_off), s.hideRelated) { e.set(K.hideRelated, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_hide_description), e.context.getString(R.string.pref_hide_description_on), e.context.getString(R.string.pref_hide_description_off), s.hideDescription) { e.set(K.hideDescription, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_hide_chapters), e.context.getString(R.string.pref_hide_chapters_on), e.context.getString(R.string.pref_hide_chapters_off), s.hideChapters) { e.set(K.hideChapters, it) },
        PrefItem.Group(e.context.getString(R.string.settings_group_filters)),
        PrefItem.Custom(e.context.getString(R.string.pref_blocked_keywords), s.blockedKeywords.joinToString(" ")) { BlockedKeywords(s, e) },
        PrefItem.Custom(e.context.getString(R.string.pref_blocked_channels), "unblock") { BlockedChannels(e) },
        PrefItem.Action(
            e.context.getString(R.string.pref_not_interested),
            if (s.notInterested.isEmpty()) e.context.getString(R.string.pref_none) else e.context.getString(R.string.pref_not_interested_count, s.notInterested.size),
            Icons.Outlined.RestartAlt,
        ) {
            if (s.notInterested.isNotEmpty()) { e.set(K.notInterested, emptySet()); e.actions.toast(e.context.getString(R.string.settings_not_interested_cleared)) }
        },
    )
}

private fun playerItems(s: AppSettings, e: SettingsEnv): List<PrefItem> {
    val codecs = listOf("auto" to e.context.getString(R.string.settings_automatic), "av1" to "AV1", "vp9" to "VP9", "h264" to "H.264 (AVC)")
    val timeouts = listOf(2, 3, 4, 5, 8, 0)
    val miniPlayers = listOf("classic" to e.context.getString(R.string.pref_mini_classic), "youtube" to e.context.getString(R.string.pref_mini_youtube))
    return listOf(
        PrefItem.Group(e.context.getString(R.string.settings_group_quality)),
        PrefItem.Choice(e.context.getString(R.string.pref_quality_wifi), QUALITIES.map { it.second }, qualityIndex(QUALITIES, s.qualityWifi), description = e.context.getString(R.string.pref_quality_wifi_desc)) { e.set(K.qualityWifi, QUALITIES[it].first) },
        PrefItem.Choice(e.context.getString(R.string.pref_quality_mobile), QUALITIES.map { it.second }, qualityIndex(QUALITIES, s.qualityMobile)) { e.set(K.qualityMobile, QUALITIES[it].first) },
        PrefItem.Toggle(e.context.getString(R.string.pref_remember_quality), e.context.getString(R.string.pref_remember_quality_on), e.context.getString(R.string.pref_remember_quality_off), s.rememberQuality) { e.set(K.rememberQuality, it) },
        PrefItem.Choice(
            e.context.getString(R.string.pref_preferred_codec), codecs.map { it.second }, idx(codecs, s.preferredCodec),
            optionDescriptions = listOf(e.context.getString(R.string.pref_codec_auto_desc), e.context.getString(R.string.pref_codec_av1_desc), e.context.getString(R.string.pref_codec_vp9_desc), e.context.getString(R.string.pref_codec_h264_desc)),
        ) { e.set(K.preferredCodec, codecs[it].first) },
        PrefItem.Group(e.context.getString(R.string.settings_group_playback)),
        floatChoice(e.context.getString(R.string.pref_default_speed), SPEEDS, s.defaultSpeed, { Format.speed(it) }) { e.set(K.defaultSpeed, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_remember_speed_ch), e.context.getString(R.string.pref_remember_speed_ch_on), e.context.getString(R.string.pref_remember_speed_ch_off), s.rememberSpeedPerChannel) { e.set(K.rememberSpeedPerChannel, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_autoplay_next), e.context.getString(R.string.pref_autoplay_next_on), e.context.getString(R.string.pref_autoplay_next_off), s.autoplayNext) { e.set(K.autoplayNext, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_end_screens), e.context.getString(R.string.pref_end_screens_on), e.context.getString(R.string.pref_end_screens_off), s.showEndScreens) { e.set(K.showEndScreens, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_loop), e.context.getString(R.string.pref_loop_on), e.context.getString(R.string.pref_loop_off), s.loop) { e.set(K.loop, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_resume_playback), e.context.getString(R.string.pref_resume_playback_on), e.context.getString(R.string.pref_resume_playback_off), s.resumePlayback) { e.set(K.resumePlayback, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_audio_only), e.context.getString(R.string.pref_audio_only_on), e.context.getString(R.string.pref_audio_only_off), s.audioOnly) { e.set(K.audioOnly, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_force_orig_audio), e.context.getString(R.string.pref_force_orig_audio_on), e.context.getString(R.string.pref_force_orig_audio_off), s.forceOriginalAudio) { e.set(K.forceOriginalAudio, it) },
        PrefItem.Group(e.context.getString(R.string.settings_group_background_pip)),
        PrefItem.Toggle(e.context.getString(R.string.pref_bg_play), e.context.getString(R.string.pref_bg_play_on), e.context.getString(R.string.pref_bg_play_off), s.backgroundPlay) { e.set(K.backgroundPlay, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_pip), e.context.getString(R.string.pref_pip_on), e.context.getString(R.string.pref_pip_off), s.autoPip) { e.set(K.autoPip, it) },
        PrefItem.Group(e.context.getString(R.string.settings_group_player_layout)),
        PrefItem.Choice(
            e.context.getString(R.string.pref_mini_player_style), miniPlayers.map { it.second }, idx(miniPlayers, s.miniPlayerStyle),
            optionDescriptions = listOf(e.context.getString(R.string.pref_mini_classic_desc), e.context.getString(R.string.pref_mini_youtube_desc)),
        ) { e.set(K.miniPlayerStyle, miniPlayers[it].first) },
        PrefItem.Toggle(e.context.getString(R.string.pref_rotate_fs), e.context.getString(R.string.pref_rotate_fs_on), e.context.getString(R.string.pref_rotate_fs_off), s.rotateToFullscreen) { e.set(K.rotateToFullscreen, it) },
        PrefItem.Choice(e.context.getString(R.string.pref_hide_controls), timeouts.map { if (it == 0) e.context.getString(R.string.player_controls_never) else e.context.getString(R.string.fmt_seconds, it) }, timeouts.indexOf(s.controlsTimeoutSec).coerceAtLeast(0)) { e.set(K.controlsTimeoutSec, timeouts[it]) },
        PrefItem.Toggle(e.context.getString(R.string.pref_show_title_player), e.context.getString(R.string.pref_show_title_player_on), e.context.getString(R.string.pref_show_title_player_off), s.showTitleInPlayer) { e.set(K.showTitleInPlayer, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_seek_thumbs), e.context.getString(R.string.pref_seek_thumbs_on), e.context.getString(R.string.pref_seek_thumbs_off), s.seekbarThumbnails) { e.set(K.seekbarThumbnails, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_progress_when_hidden), e.context.getString(R.string.pref_progress_when_hidden_on), e.context.getString(R.string.pref_progress_when_hidden_off), s.progressWhenHidden) { e.set(K.progressWhenHidden, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_seek_chapters), e.context.getString(R.string.pref_seek_chapters_on), e.context.getString(R.string.pref_seek_chapters_off), s.seekbarChapters) { e.set(K.seekbarChapters, it) },
    )
}

private fun gestureItems(s: AppSettings, e: SettingsEnv): List<PrefItem> {
    val seeks = listOf(5, 10, 15, 20, 30)
    return listOf(
        PrefItem.Group(e.context.getString(R.string.settings_group_taps)),
        PrefItem.Choice(e.context.getString(R.string.pref_double_tap_seek), seeks.map { e.context.getString(R.string.fmt_seconds, it) }, seeks.indexOf(s.doubleTapSeekSec).coerceAtLeast(1), description = e.context.getString(R.string.pref_double_tap_seek_desc)) { e.set(K.doubleTapSeekSec, seeks[it]) },
        PrefItem.Toggle(e.context.getString(R.string.pref_hold_speed), e.context.getString(R.string.pref_hold_speed_on), e.context.getString(R.string.pref_hold_speed_off), s.holdForSpeed) { e.set(K.holdForSpeed, it) },
        floatChoice(e.context.getString(R.string.pref_hold_speed_val), HOLD_SPEEDS, s.holdSpeed, { Format.speed(it) }, enabled = s.holdForSpeed) { e.set(K.holdSpeed, it) },
        PrefItem.Group(e.context.getString(R.string.settings_group_swipe_controls)),
        PrefItem.Toggle(e.context.getString(R.string.pref_swipe_brightness), e.context.getString(R.string.pref_swipe_brightness_on), e.context.getString(R.string.pref_swipe_brightness_off), s.swipeBrightness) { e.set(K.swipeBrightness, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_swipe_volume), e.context.getString(R.string.pref_swipe_volume_on), e.context.getString(R.string.pref_swipe_volume_off), s.swipeVolume) { e.set(K.swipeVolume, it) },
        PrefItem.Toggle(e.context.getString(R.string.pref_swipe_dismiss_fs), e.context.getString(R.string.pref_swipe_dismiss_fs_on), e.context.getString(R.string.pref_swipe_dismiss_fs_off), s.swipeToDismissFullscreen) { e.set(K.swipeToDismissFullscreen, it) },
    )
}

private fun captionItems(s: AppSettings, e: SettingsEnv): List<PrefItem> = listOf(
    PrefItem.Toggle(e.context.getString(R.string.pref_captions_default), e.context.getString(R.string.pref_captions_default_on), e.context.getString(R.string.pref_captions_default_off), s.captionsByDefault) { e.set(K.captionsByDefault, it) },
    PrefItem.Choice(e.context.getString(R.string.pref_caption_lang), LANGUAGES.map { if (it.first.isEmpty()) e.context.getString(R.string.pref_same_as_app) else it.second }, idx(LANGUAGES, s.captionLanguage), description = e.context.getString(R.string.pref_caption_lang_desc)) { e.set(K.captionLanguage, LANGUAGES[it].first) },
    floatChoice(e.context.getString(R.string.pref_caption_size), CAPTION_SIZES, s.captionScale, { if (it == 1f) e.context.getString(R.string.pref_caption_size_default) else "${(it * 100).toInt()}%" }) { e.set(K.captionScale, it) },
    PrefItem.Toggle(e.context.getString(R.string.pref_caption_bg), e.context.getString(R.string.pref_caption_bg_on), e.context.getString(R.string.pref_caption_bg_off), s.captionBackground) { e.set(K.captionBackground, it) },
    PrefItem.Custom(e.context.getString(R.string.pref_preview), "") { CaptionPreview(s) },
)

private fun shortsItems(s: AppSettings, e: SettingsEnv): List<PrefItem> = listOf(
    PrefItem.Toggle(e.context.getString(R.string.pref_shorts_auto_adv), e.context.getString(R.string.pref_shorts_auto_adv_on), e.context.getString(R.string.pref_shorts_auto_adv_off), s.shortsAutoAdvance) { e.set(K.shortsAutoAdvance, it) },
    PrefItem.Toggle(e.context.getString(R.string.pref_shorts_fs), e.context.getString(R.string.pref_shorts_fs_on), e.context.getString(R.string.pref_shorts_fs_off), s.shortsFullscreen) { e.set(K.shortsFullscreen, it) },
    PrefItem.Toggle(e.context.getString(R.string.pref_shorts_regular), e.context.getString(R.string.pref_shorts_regular_on), e.context.getString(R.string.pref_shorts_regular_off), s.shortsInRegularPlayer) { e.set(K.shortsInRegularPlayer, it) },
    PrefItem.Toggle(e.context.getString(R.string.pref_ryd_shorts), e.context.getString(R.string.pref_ryd_shorts_on), e.context.getString(R.string.pref_ryd_shorts_off), s.rydShorts, enabled = s.rydEnabled) { e.set(K.rydShorts, it) },
    PrefItem.Toggle(e.context.getString(R.string.pref_hide_shorts), e.context.getString(R.string.pref_hide_shorts_short), e.context.getString(R.string.pref_hide_shorts_off), s.hideShorts) { e.set(K.hideShorts, it) },
)

private fun sponsorBlockItems(s: AppSettings, e: SettingsEnv): List<PrefItem> {
    val actions = SegmentAction.entries
    val mins = listOf(0f, 1f, 2f, 3f, 5f, 10f)
    val items = mutableListOf<PrefItem>(
        PrefItem.Toggle(e.context.getString(R.string.pref_sb_enable), e.context.getString(R.string.pref_sb_enable_on), e.context.getString(R.string.pref_sb_enable_off), s.sbEnabled) { e.set(K.sbEnabled, it) },
        PrefItem.Custom(e.context.getString(R.string.pref_sb_about), "crowdsourced") {
            Text(
                e.context.getString(R.string.pref_sb_about_body),
                style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = 20.dp, vertical = 4.dp),
            )
        },
        PrefItem.Group(e.context.getString(R.string.settings_group_segments)),
    )
    SbCategory.entries.forEach { cat ->
        items += PrefItem.Choice(
            cat.label, actions.map { it.label }, actions.indexOf(s.sbAction(cat)),
            summary = s.sbAction(cat).label, description = cat.description, enabled = s.sbEnabled,
            leading = Color(cat.color),
        ) { e.scope.launch { e.c.settings.setSbAction(cat, actions[it]) } }
    }
    items += listOf(
        PrefItem.Group(e.context.getString(R.string.settings_group_behavior)),
        PrefItem.Toggle(e.context.getString(R.string.pref_sb_toast), e.context.getString(R.string.pref_sb_toast_on), e.context.getString(R.string.pref_sb_toast_off), s.sbShowToast, enabled = s.sbEnabled) { e.set(K.sbShowToast, it) },
        PrefItem.Choice(e.context.getString(R.string.pref_sb_min_dur), mins.map { if (it == 0f) e.context.getString(R.string.pref_no_minimum) else e.context.getString(R.string.fmt_seconds, it.toInt()) }, mins.indexOf(s.sbMinDuration).coerceAtLeast(0), description = e.context.getString(R.string.pref_sb_min_dur_desc), enabled = s.sbEnabled) { e.set(K.sbMinDuration, mins[it]) },
        PrefItem.Group(e.context.getString(R.string.settings_group_contributions)),
        PrefItem.Custom(e.context.getString(R.string.pref_sb_stats), "stats time saved") { SponsorBlockStats(s, e) },
        PrefItem.Action(e.context.getString(R.string.pref_sb_uid), e.context.getString(R.string.pref_sb_uid_sum), Icons.Outlined.ContentCopy) { e.copy("Private ID", s.sbUserId) },
        PrefItem.Input(e.context.getString(R.string.pref_sb_change_uid), "", e.context.getString(R.string.pref_sb_uid_sum_paste), e.context.getString(R.string.pref_sb_uid_hint)) { v ->
            if (v.length >= 30) e.set(K.sbUserId, v) else e.actions.toast(e.context.getString(R.string.pref_sb_uid_err))
        },
        PrefItem.Action(e.context.getString(R.string.pref_sb_new_uid), e.context.getString(R.string.pref_sb_new_uid_sum), Icons.Outlined.Refresh, confirm = e.context.getString(R.string.pref_sb_new_uid_confirm)) {
            e.set(K.sbUserId, SponsorBlock.newUserId()); e.actions.toast(e.context.getString(R.string.pref_sb_new_uid_done))
        },
        PrefItem.Input(e.context.getString(R.string.pref_sb_server), s.sbServer, s.sbServer, "https://sponsor.ajay.app") { v -> e.set(K.sbServer, v.ifBlank { AppSettings().sbServer }.trimEnd('/')) },
    )
    return items
}

private fun rydItems(s: AppSettings, e: SettingsEnv): List<PrefItem> = listOf(
    PrefItem.Toggle(e.context.getString(R.string.pref_ryd_show), e.context.getString(R.string.pref_ryd_show_on), e.context.getString(R.string.pref_ryd_show_off), s.rydEnabled) { e.set(K.rydEnabled, it) },
    PrefItem.Toggle(e.context.getString(R.string.pref_ryd_pct), e.context.getString(R.string.pref_ryd_pct_on), e.context.getString(R.string.pref_ryd_pct_off), s.rydPercentage, enabled = s.rydEnabled) { e.set(K.rydPercentage, it) },
    PrefItem.Toggle(e.context.getString(R.string.pref_ryd_shorts), e.context.getString(R.string.pref_ryd_shorts_on), e.context.getString(R.string.pref_ryd_shorts_off), s.rydShorts, enabled = s.rydEnabled) { e.set(K.rydShorts, it) },
    PrefItem.Custom(e.context.getString(R.string.pref_ryd_about), "returnyoutubedislike.com") {
        Text(
            e.context.getString(R.string.pref_ryd_about_body),
            style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(horizontal = 20.dp, vertical = 12.dp),
        )
    },
)

private fun deArrowItems(s: AppSettings, e: SettingsEnv): List<PrefItem> = listOf(
    PrefItem.Toggle(e.context.getString(R.string.pref_da_titles), e.context.getString(R.string.pref_da_titles_on), e.context.getString(R.string.pref_da_titles_off), s.daTitles) { e.set(K.daTitles, it) },
    PrefItem.Toggle(e.context.getString(R.string.pref_da_thumbs), e.context.getString(R.string.pref_da_thumbs_on), e.context.getString(R.string.pref_da_thumbs_off), s.daThumbnails) { e.set(K.daThumbnails, it) },
    PrefItem.Group(e.context.getString(R.string.settings_group_servers)),
    PrefItem.Input(e.context.getString(R.string.pref_da_api_server), s.daServer, s.daServer, "https://sponsor.ajay.app") { e.set(K.daServer, it.ifBlank { AppSettings().daServer }.trimEnd('/')) },
    PrefItem.Input(e.context.getString(R.string.pref_da_thumb_server), s.daThumbServer, s.daThumbServer, "https://dearrow-thumb.ajay.app") { e.set(K.daThumbServer, it.ifBlank { AppSettings().daThumbServer }.trimEnd('/')) },
)

private fun downloadItems(s: AppSettings, e: SettingsEnv): List<PrefItem> = listOf(
    PrefItem.Choice(e.context.getString(R.string.pref_dl_quality), DL_QUALITIES.map { it.second }, qualityIndex(DL_QUALITIES, s.dlQuality), description = e.context.getString(R.string.pref_dl_quality_desc)) { e.set(K.dlQuality, DL_QUALITIES[it].first) },
    PrefItem.Toggle(e.context.getString(R.string.pref_dl_audio_only), e.context.getString(R.string.pref_dl_audio_only_on), e.context.getString(R.string.pref_dl_audio_only_off), s.dlAudioOnly) { e.set(K.dlAudioOnly, it) },
    PrefItem.Toggle(e.context.getString(R.string.pref_dl_wifi_only), e.context.getString(R.string.pref_dl_wifi_only_on), e.context.getString(R.string.pref_dl_wifi_only_off), s.dlWifiOnly) { e.set(K.dlWifiOnly, it) },
    PrefItem.Toggle(
        e.context.getString(R.string.pref_dl_public), e.context.getString(R.string.pref_dl_public_on), e.context.getString(R.string.pref_dl_public_off),
        s.dlPublicFolder, enabled = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q,
    ) { e.set(K.dlPublicFolder, it) },
    PrefItem.Action(e.context.getString(R.string.pref_dl_open), null, Icons.AutoMirrored.Outlined.ArrowForward) { e.actions.openDownloads() },
)

private fun privacyItems(s: AppSettings, e: SettingsEnv): List<PrefItem> = listOf(
    PrefItem.Group(e.context.getString(R.string.settings_group_watch_history)),
    PrefItem.Toggle(e.context.getString(R.string.pref_save_watch_hist), e.context.getString(R.string.pref_save_watch_hist_on), e.context.getString(R.string.pref_save_watch_hist_off), s.saveWatchHistory) { e.set(K.saveWatchHistory, it) },
    PrefItem.Action(e.context.getString(R.string.pref_clear_watch_hist), e.context.getString(R.string.pref_clear_watch_hist_sum), Icons.Outlined.DeleteOutline, destructive = true, confirm = e.context.getString(R.string.pref_clear_watch_hist_confirm)) {
        e.scope.launch { e.c.library.clearHistory(); e.actions.toast(e.context.getString(R.string.pref_clear_watch_hist_done)) }
    },
    PrefItem.Group(e.context.getString(R.string.settings_group_search_history)),
    PrefItem.Toggle(e.context.getString(R.string.pref_save_search_hist), e.context.getString(R.string.pref_save_search_hist_on), e.context.getString(R.string.pref_save_search_hist_off), s.saveSearchHistory) { e.set(K.saveSearchHistory, it) },
    PrefItem.Action(e.context.getString(R.string.pref_clear_search_hist), null, Icons.Outlined.DeleteOutline, destructive = true, confirm = e.context.getString(R.string.pref_clear_search_hist_confirm)) {
        e.scope.launch { e.c.library.clearSearches(); e.actions.toast(e.context.getString(R.string.pref_clear_search_hist_done)) }
    },
    PrefItem.Custom(e.context.getString(R.string.pref_privacy_about), "account google") {
        Text(
            e.context.getString(R.string.pref_privacy_about_body),
            style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(horizontal = 20.dp, vertical = 16.dp),
        )
    },
)

private fun backupItems(e: SettingsEnv): List<PrefItem> = listOf(
    PrefItem.Group(e.context.getString(R.string.settings_group_import)),
    PrefItem.Action(e.context.getString(R.string.pref_import_subs), e.context.getString(R.string.pref_import_subs_sum), Icons.Outlined.FileDownload) { e.pickImport() },
    PrefItem.Action(e.context.getString(R.string.pref_restore_full), e.context.getString(R.string.pref_restore_full_sum), Icons.Outlined.RestartAlt) { e.pickRestore() },
    PrefItem.Group(e.context.getString(R.string.settings_group_export)),
    PrefItem.Action(e.context.getString(R.string.pref_export_newpipe), e.context.getString(R.string.pref_export_newpipe_sum), Icons.Outlined.FileUpload) { e.export(ExportKind.NewPipe) },
    PrefItem.Action(e.context.getString(R.string.pref_export_opml), e.context.getString(R.string.pref_export_opml_sum), Icons.Outlined.FileUpload) { e.export(ExportKind.Opml) },
    PrefItem.Action(e.context.getString(R.string.pref_export_takeout), e.context.getString(R.string.pref_export_takeout_sum), Icons.Outlined.FileUpload) { e.export(ExportKind.Takeout) },
    PrefItem.Action(e.context.getString(R.string.pref_export_full), e.context.getString(R.string.pref_export_full_sum), Icons.Outlined.FileUpload) { e.export(ExportKind.Full) },
)

private fun networkItems(s: AppSettings, e: SettingsEnv): List<PrefItem> {
    val types = listOf("none" to e.context.getString(R.string.pref_proxy_none), "http" to "HTTP", "socks" to "SOCKS5")
    return listOf(
        PrefItem.Toggle(e.context.getString(R.string.pref_ipv4_only), e.context.getString(R.string.pref_ipv4_only_on), e.context.getString(R.string.pref_ipv4_only_off), s.ipv4Only) { e.set(K.ipv4Only, it) },
        PrefItem.Group(e.context.getString(R.string.settings_group_proxy)),
        PrefItem.Choice(e.context.getString(R.string.pref_proxy_type), types.map { it.second }, idx(types, s.proxyType)) { e.set(K.proxyType, types[it].first) },
        PrefItem.Input(e.context.getString(R.string.pref_proxy_host), s.proxyHost, s.proxyHost.ifBlank { e.context.getString(R.string.pref_not_set) }, "127.0.0.1", enabled = s.proxyType != "none") { e.set(K.proxyHost, it) },
        PrefItem.Input(e.context.getString(R.string.pref_proxy_port), if (s.proxyPort > 0) s.proxyPort.toString() else "", if (s.proxyPort > 0) s.proxyPort.toString() else e.context.getString(R.string.pref_not_set), "8080", numeric = true, enabled = s.proxyType != "none") {
            e.set(K.proxyPort, it.toIntOrNull()?.coerceIn(0, 65535) ?: 0)
        },
    )
}

private fun aboutItems(s: AppSettings, e: SettingsEnv): List<PrefItem> = listOf(
    PrefItem.Custom("Stream Tube", "version") { AboutHeader() },
    PrefItem.Group(e.context.getString(R.string.settings_group_updates)),
    PrefItem.Custom(e.context.getString(R.string.pref_app_updates), "check update") { UpdateStatusRow(e) },
    PrefItem.Toggle(e.context.getString(R.string.pref_check_updates), e.context.getString(R.string.pref_check_updates_on), e.context.getString(R.string.pref_check_updates_off), s.checkUpdates) { e.set(K.checkUpdates, it) },
    PrefItem.Toggle(e.context.getString(R.string.pref_del_apk), e.context.getString(R.string.pref_del_apk_on), e.context.getString(R.string.pref_del_apk_off), s.deleteApkAfterInstall) { e.set(K.deleteApkAfterInstall, it) },
    PrefItem.Group(e.context.getString(R.string.settings_group_built_with)),
    PrefItem.Action("NewPipe Extractor", e.context.getString(R.string.pref_newpipe_desc)) { e.actions.openUrl("https://github.com/TeamNewPipe/NewPipeExtractor") },
    PrefItem.Action("SponsorBlock", "sponsor.ajay.app") { e.actions.openUrl("https://sponsor.ajay.app") },
    PrefItem.Action("Return YouTube Dislike", "returnyoutubedislike.com") { e.actions.openUrl("https://returnyoutubedislike.com") },
    PrefItem.Action("DeArrow", "dearrow.ajay.app") { e.actions.openUrl("https://dearrow.ajay.app") },
    PrefItem.Action("Jetpack Compose, Media3 (ExoPlayer), Room, Coil, OkHttp", "Apache License 2.0") {},
    PrefItem.Group(e.context.getString(R.string.settings_group_reset)),
    PrefItem.Action(e.context.getString(R.string.pref_reset_all), e.context.getString(R.string.pref_reset_all_sum), Icons.Outlined.RestartAlt, destructive = true, confirm = e.context.getString(R.string.pref_reset_all_confirm)) {
        e.scope.launch {
            val id = e.c.settings.current.sbUserId
            e.c.settings.resetAll()
            e.c.settings.set(K.sbUserId, id)
            e.actions.toast(e.context.getString(R.string.pref_reset_all_done))
        }
    },
)

// ------------------------------------------------------------------ custom rows

@Composable
private fun AboutHeader() {
    Column(Modifier.fillMaxWidth().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        AppLogo()
        Spacer(Modifier.height(10.dp))
        Text(stringResource(R.string.settings_version, BuildConfig.VERSION_NAME), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.height(4.dp))
        Text(stringResource(R.string.settings_about_tagline), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun UpdateStatusRow(e: SettingsEnv) {
    val state by e.c.updater.state.collectAsState()
    UpdateStatusRow(state, onCheck = { e.c.updater.checkForUpdate(manual = true) }, onUpdate = { e.c.updater.openDialog() })
}

@Composable
internal fun UpdateStatusRow(state: com.streamtube.app.data.update.UpdateState, onCheck: () -> Unit, onUpdate: () -> Unit) {
    val idleText = "Check GitHub Releases for a newer APK"
    val currentText = "You have the latest version (${BuildConfig.VERSION_NAME})"
    val subtitle = when (val st = state) {
        com.streamtube.app.data.update.UpdateState.Idle -> idleText
        com.streamtube.app.data.update.UpdateState.Checking -> "Checking…"
        com.streamtube.app.data.update.UpdateState.UpToDate -> currentText
        is com.streamtube.app.data.update.UpdateState.Available -> "Version ${st.release.version} is available"
        is com.streamtube.app.data.update.UpdateState.Downloading -> "Downloading… ${(st.progress * 100).toInt()}%"
        is com.streamtube.app.data.update.UpdateState.ReadyToInstall -> "Version ${st.release.version} ready to install"
        is com.streamtube.app.data.update.UpdateState.Error -> st.message
    }
    val measurer = rememberTextMeasurer()
    val labelStyle = MaterialTheme.typography.labelLarge
    val padding = ButtonDefaults.TextButtonContentPadding
    val slotWidth = with(LocalDensity.current) {
        maxOf(measurer.measure("Check", labelStyle).size.width, measurer.measure("Update", labelStyle).size.width).toDp()
    } + padding.calculateLeftPadding(androidx.compose.ui.unit.LayoutDirection.Ltr) + padding.calculateRightPadding(androidx.compose.ui.unit.LayoutDirection.Ltr)
    val actionSlot = Modifier.width(maxOf(ButtonDefaults.MinWidth, slotWidth))
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text("Updates", style = MaterialTheme.typography.bodyLarge)
            BoxWithConstraints(Modifier.fillMaxWidth()) {
                val style = MaterialTheme.typography.bodyMedium
                // Reserve only the lines the resting status needs at this width and font scale.
                val lines = maxOf(
                    measurer.measure(idleText, style, constraints = constraints).lineCount,
                    measurer.measure(currentText, style, constraints = constraints).lineCount,
                )
                Text(subtitle, minLines = lines, style = style, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
        }
        Spacer(Modifier.width(12.dp))
        when (val st = state) {
            is com.streamtube.app.data.update.UpdateState.Available,
            is com.streamtube.app.data.update.UpdateState.ReadyToInstall -> {
                TextButton(onClick = onUpdate, modifier = actionSlot) { Text(stringResource(R.string.update_action)) }
            }
            com.streamtube.app.data.update.UpdateState.Checking,
            is com.streamtube.app.data.update.UpdateState.Downloading -> {
                Box(actionSlot.height(48.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(Modifier.size(20.dp), strokeWidth = 2.dp)
                }
            }
            else -> {
                TextButton(onClick = onCheck, modifier = actionSlot) { Text(stringResource(R.string.settings_check)) }
            }
        }
    }
}

@Composable
private fun CaptionPreview(s: AppSettings) {
    Box(
        Modifier.padding(horizontal = 20.dp, vertical = 8.dp).fillMaxWidth().height(120.dp).clip(RoundedCornerShape(12.dp))
            .background(androidx.compose.ui.graphics.Brush.linearGradient(listOf(Color(0xFF3A4A5A), Color(0xFF1B2530)))),
        contentAlignment = Alignment.BottomCenter,
    ) {
        Text(
            "Captions look like this",
            color = Color.White,
            fontSize = MaterialTheme.typography.bodyLarge.fontSize * s.captionScale,
            style = if (s.captionBackground) MaterialTheme.typography.bodyLarge else MaterialTheme.typography.bodyLarge.copy(
                shadow = androidx.compose.ui.graphics.Shadow(Color.Black, blurRadius = 6f),
            ),
            modifier = Modifier.padding(bottom = 14.dp)
                .then(if (s.captionBackground) Modifier.background(Color.Black.copy(alpha = 0.75f)).padding(horizontal = 6.dp, vertical = 2.dp) else Modifier),
        )
    }
}

@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
private fun BlockedKeywords(s: AppSettings, e: SettingsEnv) {
    var text by rememberSaveable { mutableStateOf("") }
    fun add() {
        val k = text.trim()
        if (k.isNotEmpty()) e.set(K.blockedKeywords, s.blockedKeywords + k)
        text = ""
    }
    Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp)) {
        Text("Blocked keywords", style = MaterialTheme.typography.bodyLarge)
        Text(stringResource(R.string.settings_keywords_desc), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.height(8.dp))
        OutlinedTextField(
            text, { text = it }, singleLine = true, placeholder = { Text("Add a keyword") },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done), keyboardActions = KeyboardActions(onDone = { add() }),
            trailingIcon = { TextButton(onClick = { add() }, enabled = text.isNotBlank()) { Text(stringResource(R.string.settings_add)) } },
            modifier = Modifier.fillMaxWidth(),
        )
        if (s.blockedKeywords.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(top = 8.dp)) {
            s.blockedKeywords.sorted().forEach { k ->
                InputChip(
                    selected = false, onClick = { e.set(K.blockedKeywords, s.blockedKeywords - k) }, label = { Text(k) },
                    trailingIcon = { Icon(Icons.Outlined.Close, "Remove $k", Modifier.size(16.dp)) },
                )
            }
        }
    }
}

@Composable
private fun BlockedChannels(e: SettingsEnv) {
    val blocked by e.c.library.blocked.collectAsState(emptyList())
    Column(Modifier.fillMaxWidth().padding(vertical = 8.dp)) {
        Text("Blocked channels", style = MaterialTheme.typography.bodyLarge, modifier = Modifier.padding(horizontal = 20.dp))
        Text(
            if (blocked.isEmpty()) "Block channels from a video's menu or the channel page." else "Their videos are hidden everywhere.",
            style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(horizontal = 20.dp),
        )
        blocked.forEach { b ->
            Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(b.name, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f).clickable { e.actions.openChannel(b.url, b.name) }.padding(vertical = 12.dp))
                TextButton(onClick = { e.scope.launch { e.c.library.unblock(b.url) } }) { Text(stringResource(R.string.settings_unblock)) }
            }
        }
    }
}

@Composable
private fun SponsorBlockStats(s: AppSettings, e: SettingsEnv) {
    var reload by remember { mutableIntStateOf(0) }
    val stats by produceState<Result<com.streamtube.app.data.services.SbUserInfo>?>(null, s.sbUserId, s.sbServer, reload) {
        value = null
        value = runCatching { e.c.sponsorBlock.userInfo(s.sbServer, s.sbUserId) }
    }
    Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp)) {
        val r = stats
        when {
            s.sbUserId.isBlank() -> Text(stringResource(R.string.settings_stats_no_id), style = MaterialTheme.typography.bodyMedium)
            r == null -> Row(verticalAlignment = Alignment.CenterVertically) {
                CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp); Spacer(Modifier.width(10.dp))
                Text(stringResource(R.string.settings_stats_loading), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            r.isFailure -> Row(verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.settings_stats_error), style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
                TextButton(onClick = { reload++ }) { Text(stringResource(R.string.action_retry)) }
            }
            else -> {
                val u = r.getOrThrow()
                if (u.segmentCount == 0) Text(stringResource(R.string.settings_stats_empty), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                else Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    StatTile("Segments", u.segmentCount.toString(), Modifier.weight(1f))
                    StatTile("Skips by others", Format.compact(LocalResources.current, u.viewCount), Modifier.weight(1f))
                    StatTile("Time saved", "${(u.minutesSaved / 60).let { if (it >= 1) "%.1f h".format(it) else "${u.minutesSaved.toInt()} min" }}", Modifier.weight(1f))
                }
            }
        }
    }
}

@Composable
private fun StatTile(label: String, value: String, modifier: Modifier) {
    Column(modifier.clip(RoundedCornerShape(12.dp)).background(StreamTubeTheme.extra.chip).padding(12.dp)) {
        Text(value, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
        Text(label, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

// ---------------------------------------------------------------- the screen

@Composable
fun SettingsScreen(category: String?) {
    val c = LocalContainer.current
    val actions = LocalActions.current
    val s = LocalSettings.current
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var pendingExport by remember { mutableStateOf<ExportKind?>(null) }
    var busy by remember { mutableStateOf<String?>(null) }

    val importLauncher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) scope.launch {
            busy = "Importing…"
            val msg = runCatching { importSubscriptions(c, context, uri) }.getOrElse { "Import failed: ${it.message ?: it::class.java.simpleName}" }
            busy = null
            actions.toast(msg)
        }
    }
    val restoreLauncher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) scope.launch {
            busy = "Restoring…"
            val msg = runCatching {
                val text = readText(context, uri)
                if (SubscriptionFormats.detect(text) != SubscriptionFormats.Format.StreamTube) error("This isn't a StreamTube backup")
                val r = FullBackup.restore(text, c.db, c.settings)
                "Restored ${r.subscriptions} new subscriptions, ${r.history} history entries and ${r.playlists} playlists"
            }.getOrElse { "Restore failed: ${it.message ?: it::class.java.simpleName}" }
            busy = null
            actions.toast(msg)
        }
    }
    val exportLauncher = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("*/*")) { uri ->
        val kind = pendingExport
        pendingExport = null
        if (uri != null && kind != null) scope.launch {
            busy = "Exporting…"
            val msg = runCatching {
                val subs = c.db.subscriptions().list()
                val text = when (kind) {
                    ExportKind.NewPipe -> SubscriptionFormats.toNewPipe(subs)
                    ExportKind.Opml -> SubscriptionFormats.toOpml(subs)
                    ExportKind.Takeout -> SubscriptionFormats.toTakeoutCsv(subs)
                    ExportKind.Full -> FullBackup.export(c.db, c.settings)
                }
                withContext(Dispatchers.IO) {
                    context.contentResolver.openOutputStream(uri, "wt")!!.use { it.write(text.toByteArray()) }
                }
                if (kind == ExportKind.Full) "Backup saved" else "Exported ${subs.size} subscriptions"
            }.getOrElse { "Export failed: ${it.message ?: it::class.java.simpleName}" }
            busy = null
            actions.toast(msg)
        }
    }
    val env = SettingsEnv(
        c, actions, scope, context,
        pickImport = { importLauncher.launch(arrayOf("*/*")) },
        pickRestore = { restoreLauncher.launch(arrayOf("application/json", "*/*")) },
        export = { kind -> pendingExport = kind; exportLauncher.launch(kind.fileName) },
    )

    val categories = settingsCategories(context)
    val cat = categories.firstOrNull { it.key == category }
    Column(Modifier.fillMaxSize()) {
        if (cat == null) RootSettings(s, env, categories) else {
            BackTopBar(cat.title)
            Box(Modifier.fillMaxSize()) {
                PrefList(categoryItems(cat.key, s, env), Modifier.fillMaxSize())
                busy?.let { BusyBanner(it, Modifier.align(Alignment.BottomCenter)) }
            }
        }
    }
}

@Composable
private fun BusyBanner(text: String, modifier: Modifier) {
    Row(
        modifier.padding(16.dp).clip(RoundedCornerShape(12.dp)).background(MaterialTheme.colorScheme.inverseSurface).padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp, color = MaterialTheme.colorScheme.inverseOnSurface)
        Spacer(Modifier.width(12.dp))
        Text(text, color = MaterialTheme.colorScheme.inverseOnSurface)
    }
}

@Composable
private fun RootSettings(s: AppSettings, env: SettingsEnv, categories: List<SettingsCategory>) {
    var query by rememberSaveable { mutableStateOf("") }
    BackTopBar(stringResource(R.string.settings_title))
    Row(
        Modifier.padding(horizontal = 16.dp, vertical = 6.dp).fillMaxWidth().clip(RoundedCornerShape(28.dp))
            .background(StreamTubeTheme.extra.chip).padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(Icons.Outlined.Search, null, tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.width(12.dp))
        Box(Modifier.weight(1f)) {
            if (query.isEmpty()) Text(stringResource(R.string.settings_search), color = MaterialTheme.colorScheme.onSurfaceVariant, style = MaterialTheme.typography.bodyLarge)
            BasicTextField(
                query, { query = it }, singleLine = true,
                textStyle = MaterialTheme.typography.bodyLarge.copy(color = MaterialTheme.colorScheme.onSurface),
                cursorBrush = SolidColor(MaterialTheme.colorScheme.primary), modifier = Modifier.fillMaxWidth(),
            )
        }
        if (query.isNotEmpty()) IconButton(onClick = { query = "" }, modifier = Modifier.size(24.dp)) { Icon(Icons.Outlined.Close, stringResource(R.string.settings_clear)) }
    }
    AnimatedContent(query.isBlank(), transitionSpec = { fadeIn() togetherWith fadeOut() }, label = "settingsSearch") { browsing ->
        if (browsing) LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
            item(key = "account") { AccountEntry(env) }
            items(categories, key = { it.key }) { cat ->
                BaseRow(cat.title, cat.summary, onClick = { env.actions.openSettings(cat.key) }, leading = {
                    Box(Modifier.size(40.dp).clip(CircleShape).background(MaterialTheme.colorScheme.primary.copy(alpha = 0.14f)), contentAlignment = Alignment.Center) {
                        Icon(cat.icon, null, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.size(22.dp))
                    }
                })
            }
        } else {
            val words = query.trim().lowercase().split(' ').filter { it.isNotBlank() }
            val index = remember(categories, s, env) {
                categories.map { it to categoryItems(it.key, s, env) }
            }
            val results = index.flatMap { (cat, items) ->
                var group = ""
                items.mapNotNull { item ->
                    if (item is PrefItem.Group) {
                        group = item.title
                        null
                    } else {
                        val text = "${cat.title} $group ${item.search}"
                        if (words.all { text.contains(it, ignoreCase = true) }) cat to item else null
                    }
                }
            }
            if (results.isEmpty()) StateMessage(Icons.Outlined.Tune, stringResource(R.string.settings_empty))
            else LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 24.dp)) {
                var last: SettingsCategory? = null
                results.forEachIndexed { i, (cat, item) ->
                    if (cat != last) {
                        last = cat
                        item(key = "h:${cat.key}") {
                            Text(cat.title, style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.primary, fontWeight = FontWeight.SemiBold,
                                modifier = Modifier.padding(start = 20.dp, top = 18.dp, bottom = 4.dp))
                        }
                    }
                    item(key = "r:$i:${item.title}") { PrefRow(item) }
                }
            }
        }
    }
}

/** The account row at the top of Settings, like ReVanced's account entry. */
@Composable
private fun AccountEntry(env: SettingsEnv) {
    val account by env.c.account.account.collectAsState(null)
    BaseRow(
        account?.name ?: stringResource(R.string.settings_sign_in),
        account?.let { listOfNotNull(it.handle, stringResource(R.string.settings_account_signed_in)).joinToString(" · ") } ?: stringResource(R.string.settings_account_signed_out),
        onClick = { env.actions.openAccount() },
        leading = {
            if (account?.avatar != null) com.streamtube.app.ui.components.Avatar(account?.avatar, 40.dp)
            else Box(Modifier.size(40.dp).clip(CircleShape).background(MaterialTheme.colorScheme.primary.copy(alpha = 0.14f)), contentAlignment = Alignment.Center) {
                Icon(Icons.Outlined.AccountCircle, null, tint = MaterialTheme.colorScheme.primary, modifier = Modifier.size(22.dp))
            }
        },
    )
}

private suspend fun readText(context: Context, uri: Uri): String = withContext(Dispatchers.IO) {
    context.contentResolver.openInputStream(uri)!!.use { it.readBytes().toString(Charsets.UTF_8) }
}

/** Imports subscriptions from any supported file; a full backup restores just its subscriptions. */
suspend fun importSubscriptions(c: AppContainer, context: Context, uri: Uri): String {
    val text = readText(context, uri)
    val format = SubscriptionFormats.detect(text) ?: error("Unrecognised file")
    val subs = withContext(Dispatchers.Default) { SubscriptionFormats.parse(text, format) }
    if (subs.isEmpty()) return "No YouTube channels found in this ${format.label} file"
    val added = c.library.importSubscriptions(subs)
    if (added > 0) c.scope.launch { runCatching { c.feed.refresh() } }
    return "Imported $added new of ${subs.size} channels from ${format.label}"
}


private val SPEEDS = listOf(0.25f, 0.5f, 0.75f, 1f, 1.25f, 1.5f, 1.75f, 2f, 2.5f, 3f)
private val HOLD_SPEEDS = listOf(1.5f, 2f, 2.5f, 3f, 4f)
private val CAPTION_SIZES = listOf(0.5f, 0.75f, 1f, 1.25f, 1.5f, 1.75f, 2f)

/** A choice between fixed numbers; a stored value between two steps selects the nearest. */
private fun floatChoice(
    title: String,
    values: List<Float>,
    current: Float,
    label: (Float) -> String,
    enabled: Boolean = true,
    set: (Float) -> Unit,
) = PrefItem.Choice(
    title, values.map(label), values.indices.minBy { kotlin.math.abs(values[it] - current) }, enabled = enabled,
) { set(values[it]) }
