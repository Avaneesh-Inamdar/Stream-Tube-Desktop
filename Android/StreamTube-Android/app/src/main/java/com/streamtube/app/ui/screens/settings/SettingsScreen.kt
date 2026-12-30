package com.streamtube.app.ui.screens.settings

import com.streamtube.app.appText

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
import com.streamtube.app.ui.components.Spinner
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
import com.streamtube.app.ui.descriptionRes
import com.streamtube.app.ui.labelRes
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

private val QUALITIES get() = listOf(0 to appText(R.string.ui_auto), 2160 to "2160p (4K)", 1440 to "1440p", 1080 to "1080p", 720 to "720p", 480 to "480p", 360 to "360p", 240 to "240p", 144 to "144p")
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
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) actions.toast(appText(R.string.ui_1_copied, label))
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
    val feeds = listOf("foryou" to e.context.getString(R.string.ui_for_you), "subscriptions" to e.context.getString(R.string.ui_subscriptions_only))
    return listOf(
        PrefItem.Group(e.context.getString(R.string.nav_home)),
        PrefItem.Choice(
            e.context.getString(R.string.ui_home_feed), feeds.map { it.second }, idx(feeds, s.homeFeed),
            optionDescriptions = listOf(e.context.getString(R.string.ui_related_to_what_you_watch_mixed_with_new), e.context.getString(R.string.ui_only_the_latest_videos_from_channels_you_follow)),
        ) { e.set(K.homeFeed, feeds[it].first) },
        PrefItem.Toggle(e.context.getString(R.string.ui_hide_explore_chips), e.context.getString(R.string.ui_home_shows_only_all_and_recently_uploaded), e.context.getString(R.string.ui_home_shows_gaming_music_podcasts_live_and_movies), s.hideExplore) { e.set(K.hideExplore, it) },
        PrefItem.Group(e.context.getString(R.string.settings_group_hidden_videos)),
        PrefItem.Toggle(e.context.getString(R.string.ui_hide_shorts), e.context.getString(R.string.ui_shorts_are_hidden_from_feeds_search_and_the), e.context.getString(R.string.ui_shorts_are_shown), s.hideShorts) { e.set(K.hideShorts, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_hide_shorts_button), e.context.getString(R.string.ui_the_shorts_tab_is_removed_from_the_navigation), e.context.getString(R.string.ui_the_shorts_tab_is_shown), s.hideShortsNavButton) { e.set(K.hideShortsNavButton, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_hide_live_streams), e.context.getString(R.string.ui_live_streams_are_hidden_from_feeds), e.context.getString(R.string.ui_live_streams_are_shown), s.hideLive) { e.set(K.hideLive, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_hide_upcoming_premieres), e.context.getString(R.string.ui_scheduled_videos_are_hidden), e.context.getString(R.string.ui_scheduled_videos_are_shown), s.hideUpcoming) { e.set(K.hideUpcoming, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_hide_watched_videos), e.context.getString(R.string.ui_videos_in_your_history_are_hidden_from_feeds), e.context.getString(R.string.ui_watched_videos_show_a_progress_bar), s.hideWatched) { e.set(K.hideWatched, it) },
        PrefItem.Group(e.context.getString(R.string.settings_group_video_details)),
        PrefItem.Toggle(e.context.getString(R.string.ui_hide_channel_avatars), e.context.getString(R.string.ui_feeds_show_no_channel_pictures), e.context.getString(R.string.ui_channel_pictures_are_shown), s.hideChannelAvatars) { e.set(K.hideChannelAvatars, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_hide_view_counts), e.context.getString(R.string.ui_view_counts_are_hidden), e.context.getString(R.string.ui_view_counts_are_shown), s.hideViewCounts) { e.set(K.hideViewCounts, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_hide_subscriber_counts), e.context.getString(R.string.ui_subscriber_counts_are_hidden), e.context.getString(R.string.ui_subscriber_counts_are_shown), s.hideSubscriberCounts) { e.set(K.hideSubscriberCounts, it) },
        PrefItem.Group(e.context.getString(R.string.settings_group_watch_page)),
        PrefItem.Toggle(e.context.getString(R.string.ui_hide_comments), e.context.getString(R.string.ui_the_comments_section_is_hidden), e.context.getString(R.string.ui_comments_are_shown), s.hideComments) { e.set(K.hideComments, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_hide_related_videos), e.context.getString(R.string.ui_no_suggestions_under_the_video), e.context.getString(R.string.ui_related_videos_are_shown), s.hideRelated) { e.set(K.hideRelated, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_hide_description), e.context.getString(R.string.ui_the_description_box_is_hidden), e.context.getString(R.string.ui_the_description_box_is_shown), s.hideDescription) { e.set(K.hideDescription, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_hide_chapters), e.context.getString(R.string.ui_chapters_are_hidden_from_the_page_and_the), e.context.getString(R.string.ui_chapters_are_shown), s.hideChapters) { e.set(K.hideChapters, it) },
        PrefItem.Group(e.context.getString(R.string.settings_group_filters)),
        PrefItem.Custom(e.context.getString(R.string.ui_blocked_keywords), s.blockedKeywords.joinToString(" ")) { BlockedKeywords(s, e) },
        PrefItem.Custom(e.context.getString(R.string.ui_blocked_channels), "unblock") { BlockedChannels(e) },
        PrefItem.Action(
            e.context.getString(R.string.ui_videos_marked_not_interested),
            if (s.notInterested.isEmpty()) e.context.getString(R.string.ui_none_2) else e.context.getString(R.string.ui_1_hidden_from_your_feeds_tap_to_show, s.notInterested.size),
            Icons.Outlined.RestartAlt,
        ) {
            if (s.notInterested.isNotEmpty()) { e.set(K.notInterested, emptySet()); e.actions.toast(e.context.getString(R.string.ui_those_videos_can_show_up_in_your_feeds)) }
        },
    )
}

private fun playerItems(s: AppSettings, e: SettingsEnv): List<PrefItem> {
    val codecs = listOf("auto" to e.context.getString(R.string.ui_automatic), "av1" to "AV1", "vp9" to "VP9", "h264" to "H.264 (AVC)")
    val timeouts = listOf(2, 3, 4, 5, 8)
    val miniPlayers = listOf("classic" to e.context.getString(R.string.ui_docked_bar_classic), "youtube" to e.context.getString(R.string.ui_floating_window_youtube))
    return listOf(
        PrefItem.Group(e.context.getString(R.string.settings_group_quality)),
        PrefItem.Choice(e.context.getString(R.string.ui_default_quality_on_wi_fi), QUALITIES.map { it.second }, qualityIndex(QUALITIES, s.qualityWifi), description = e.context.getString(R.string.ui_maximum_resolution_to_start_videos_at)) { e.set(K.qualityWifi, QUALITIES[it].first) },
        PrefItem.Choice(e.context.getString(R.string.ui_default_quality_on_mobile_data), QUALITIES.map { it.second }, qualityIndex(QUALITIES, s.qualityMobile)) { e.set(K.qualityMobile, QUALITIES[it].first) },
        PrefItem.Toggle(e.context.getString(R.string.ui_remember_last_quality), e.context.getString(R.string.ui_the_quality_you_pick_becomes_the_default), e.context.getString(R.string.ui_each_video_starts_at_the_default_quality), s.rememberQuality) { e.set(K.rememberQuality, it) },
        PrefItem.Choice(
            e.context.getString(R.string.ui_preferred_codec), codecs.map { it.second }, idx(codecs, s.preferredCodec),
            optionDescriptions = listOf(e.context.getString(R.string.ui_picks_what_your_device_decodes_best), e.context.getString(R.string.ui_best_quality_per_bit_needs_hardware_support_for), e.context.getString(R.string.ui_widely_supported_up_to_4k), e.context.getString(R.string.ui_most_compatible_max_1080p_least_battery_use)),
        ) { e.set(K.preferredCodec, codecs[it].first) },
        PrefItem.Group(e.context.getString(R.string.settings_group_playback)),
        floatChoice(e.context.getString(R.string.ui_default_speed), SPEEDS, s.defaultSpeed, { Format.speed(it) }) { e.set(K.defaultSpeed, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_remember_speed_per_channel), e.context.getString(R.string.ui_each_channel_keeps_the_speed_you_last_used), e.context.getString(R.string.ui_every_video_starts_at_the_default_speed), s.rememberSpeedPerChannel) { e.set(K.rememberSpeedPerChannel, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_autoplay_next_video), e.context.getString(R.string.ui_the_next_video_in_the_queue_or_up), e.context.getString(R.string.ui_playback_stops_at_the_end), s.autoplayNext) { e.set(K.autoplayNext, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_end_screen_cards), e.context.getString(R.string.ui_the_creator_s_suggested_videos_and_channel_show), e.context.getString(R.string.ui_end_screen_cards_are_hidden), s.showEndScreens) { e.set(K.showEndScreens, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_loop_videos_by_default), e.context.getString(R.string.ui_videos_repeat), e.context.getString(R.string.ui_videos_play_once), s.loop) { e.set(K.loop, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_resume_where_you_left_off), e.context.getString(R.string.ui_videos_continue_from_where_you_stopped), e.context.getString(R.string.ui_videos_start_from_the_beginning), s.resumePlayback) { e.set(K.resumePlayback, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_audio_only_by_default), e.context.getString(R.string.ui_videos_start_as_audio_saving_data), e.context.getString(R.string.ui_videos_start_with_picture), s.audioOnly) { e.set(K.audioOnly, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_force_original_audio), e.context.getString(R.string.ui_plays_the_original_language_instead_of_auto_dubbed), e.context.getString(R.string.ui_uses_youtube_s_default_audio_track), s.forceOriginalAudio) { e.set(K.forceOriginalAudio, it) },
        PrefItem.Group(e.context.getString(R.string.settings_group_background_pip)),
        PrefItem.Toggle(e.context.getString(R.string.ui_background_play), e.context.getString(R.string.ui_keeps_playing_with_the_screen_off_or_in), e.context.getString(R.string.ui_pauses_when_you_leave_the_app), s.backgroundPlay) { e.set(K.backgroundPlay, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_picture_in_picture), e.context.getString(R.string.ui_leaving_the_app_during_playback_opens_a_small), e.context.getString(R.string.ui_leaving_the_app_doesn_t_open_a_window), s.autoPip) { e.set(K.autoPip, it) },
        PrefItem.Group(e.context.getString(R.string.settings_group_player_layout)),
        PrefItem.Choice(
            e.context.getString(R.string.ui_mini_player_style), miniPlayers.map { it.second }, idx(miniPlayers, s.miniPlayerStyle),
            optionDescriptions = listOf(e.context.getString(R.string.ui_a_full_width_bar_above_the_tabs_with), e.context.getString(R.string.ui_a_small_video_you_can_drag_pinch_to)),
        ) { e.set(K.miniPlayerStyle, miniPlayers[it].first) },
        PrefItem.Toggle(e.context.getString(R.string.ui_rotate_to_fullscreen), e.context.getString(R.string.ui_turning_the_phone_sideways_opens_fullscreen), e.context.getString(R.string.ui_fullscreen_opens_only_from_its_button), s.rotateToFullscreen) { e.set(K.rotateToFullscreen, it) },
        PrefItem.Choice(e.context.getString(R.string.ui_hide_controls_after), timeouts.map { e.context.getString(R.string.ui_1_seconds, it) }, timeouts.indexOf(s.controlsTimeoutSec).coerceAtLeast(0)) { e.set(K.controlsTimeoutSec, timeouts[it]) },
        PrefItem.Toggle(e.context.getString(R.string.ui_show_video_title_in_player), e.context.getString(R.string.ui_the_title_shows_in_the_top_corner_of), e.context.getString(R.string.ui_the_player_shows_no_title), s.showTitleInPlayer) { e.set(K.showTitleInPlayer, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_seek_bar_preview_thumbnails), e.context.getString(R.string.ui_dragging_the_seek_bar_shows_a_preview_frame), e.context.getString(R.string.ui_dragging_shows_only_the_time), s.seekbarThumbnails) { e.set(K.seekbarThumbnails, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_progress_line_when_controls_are_hidden), e.context.getString(R.string.ui_a_thin_line_stays_along_the_bottom_of), e.context.getString(R.string.ui_the_line_hides_with_the_controls), s.progressWhenHidden) { e.set(K.progressWhenHidden, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_chapters_on_the_seek_bar), e.context.getString(R.string.ui_the_seek_bar_is_split_at_chapters), e.context.getString(R.string.ui_the_seek_bar_is_one_line), s.seekbarChapters) { e.set(K.seekbarChapters, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_hide_extra_player_buttons), e.context.getString(R.string.ui_like_dislike_comments_save_share_and_more_videos), e.context.getString(R.string.ui_the_extra_buttons_show_under_the_fullscreen_seek), s.hidePlayerActions) { e.set(K.hidePlayerActions, it) },
    )
}

private fun gestureItems(s: AppSettings, e: SettingsEnv): List<PrefItem> {
    val seeks = listOf(5, 10, 15, 20, 30)
    return listOf(
        PrefItem.Group(e.context.getString(R.string.settings_group_taps)),
        PrefItem.Choice(e.context.getString(R.string.ui_double_tap_to_seek), seeks.map { e.context.getString(R.string.ui_1_seconds, it) }, seeks.indexOf(s.doubleTapSeekSec).coerceAtLeast(0), description = e.context.getString(R.string.ui_double_tap_the_left_or_right_side_of)) { e.set(K.doubleTapSeekSec, seeks[it]) },
        PrefItem.Toggle(e.context.getString(R.string.ui_hold_for_speed), e.context.getString(R.string.ui_touch_and_hold_the_player_to_play_faster), e.context.getString(R.string.ui_holding_does_nothing), s.holdForSpeed) { e.set(K.holdForSpeed, it) },
        floatChoice(e.context.getString(R.string.ui_hold_speed), HOLD_SPEEDS, s.holdSpeed, { Format.speed(it) }, enabled = s.holdForSpeed) { e.set(K.holdSpeed, it) },
        PrefItem.Group(e.context.getString(R.string.settings_group_swipe_controls)),
        PrefItem.Toggle(e.context.getString(R.string.ui_swipe_for_brightness), e.context.getString(R.string.ui_swipe_up_or_down_on_the_left_side), e.context.getString(R.string.ui_swiping_on_the_left_side_does_nothing), s.swipeBrightness) { e.set(K.swipeBrightness, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_swipe_for_volume), e.context.getString(R.string.ui_swipe_up_or_down_on_the_right_side), e.context.getString(R.string.ui_swiping_on_the_right_side_does_nothing), s.swipeVolume) { e.set(K.swipeVolume, it) },
        PrefItem.Toggle(e.context.getString(R.string.ui_swipe_down_to_exit_fullscreen), e.context.getString(R.string.ui_swiping_down_in_the_middle_leaves_fullscreen), e.context.getString(R.string.ui_use_the_button_to_leave_fullscreen), s.swipeToDismissFullscreen) { e.set(K.swipeToDismissFullscreen, it) },
    )
}

private fun captionItems(s: AppSettings, e: SettingsEnv): List<PrefItem> = listOf(
    PrefItem.Toggle(e.context.getString(R.string.ui_captions_on_by_default), e.context.getString(R.string.ui_captions_turn_on_when_a_video_has_them), e.context.getString(R.string.ui_turn_captions_on_from_the_player), s.captionsByDefault) { e.set(K.captionsByDefault, it) },
    PrefItem.Choice(e.context.getString(R.string.ui_preferred_language), LANGUAGES.map { if (it.first.isEmpty()) e.context.getString(R.string.ui_same_as_the_app) else it.second }, idx(LANGUAGES, s.captionLanguage), description = e.context.getString(R.string.ui_used_when_captions_turn_on_automatically_auto_generated)) { e.set(K.captionLanguage, LANGUAGES[it].first) },
    floatChoice(e.context.getString(R.string.ui_caption_size), CAPTION_SIZES, s.captionScale, { if (it == 1f) e.context.getString(R.string.ui_100_default) else "${(it * 100).toInt()}%" }) { e.set(K.captionScale, it) },
    PrefItem.Choice(e.context.getString(R.string.ui_caption_alignment), listOf(e.context.getString(R.string.ui_left), e.context.getString(R.string.ui_center), e.context.getString(R.string.ui_right)), CAPTION_ALIGNS.indexOf(s.captionAlign).coerceAtLeast(0), description = e.context.getString(R.string.ui_where_captions_sit_on_the_video)) { e.set(K.captionAlign, CAPTION_ALIGNS[it]) },
    PrefItem.Toggle(e.context.getString(R.string.ui_caption_background), e.context.getString(R.string.ui_captions_sit_on_a_dark_box), e.context.getString(R.string.ui_captions_have_an_outline_and_no_box), s.captionBackground) { e.set(K.captionBackground, it) },
    PrefItem.Custom(e.context.getString(R.string.ui_preview), "") { CaptionPreview(s) },
)

private fun shortsItems(s: AppSettings, e: SettingsEnv): List<PrefItem> = listOf(
    PrefItem.Toggle(e.context.getString(R.string.ui_play_next_automatically), e.context.getString(R.string.ui_the_next_short_plays_when_one_ends), e.context.getString(R.string.ui_shorts_loop_until_you_swipe), s.shortsAutoAdvance) { e.set(K.shortsAutoAdvance, it) },
    PrefItem.Toggle(e.context.getString(R.string.ui_full_screen_shorts), e.context.getString(R.string.ui_the_navigation_bar_and_system_bars_hide_while), e.context.getString(R.string.ui_the_navigation_bar_stays_below_shorts), s.shortsFullscreen) { e.set(K.shortsFullscreen, it) },
    PrefItem.Toggle(e.context.getString(R.string.ui_open_shorts_in_the_regular_player), e.context.getString(R.string.ui_shorts_open_like_normal_videos_with_the_seek), e.context.getString(R.string.ui_shorts_open_in_the_vertical_shorts_player), s.shortsInRegularPlayer) { e.set(K.shortsInRegularPlayer, it) },
    PrefItem.Toggle(e.context.getString(R.string.ui_dislikes_on_shorts), e.context.getString(R.string.ui_return_youtube_dislike_counts_show_on_shorts), e.context.getString(R.string.ui_shorts_show_no_dislike_count), s.rydShorts, enabled = s.rydEnabled) { e.set(K.rydShorts, it) },
    PrefItem.Toggle(e.context.getString(R.string.ui_hide_shorts), e.context.getString(R.string.ui_shorts_are_hidden_from_feeds_and_search), e.context.getString(R.string.ui_shorts_are_shown), s.hideShorts) { e.set(K.hideShorts, it) },
)

private fun sponsorBlockItems(s: AppSettings, e: SettingsEnv): List<PrefItem> {
    val actions = SegmentAction.entries
    val mins = listOf(0f, 1f, 2f, 3f, 5f, 10f)
    val items = mutableListOf<PrefItem>(
        PrefItem.Toggle(e.context.getString(R.string.ui_enable_sponsorblock), e.context.getString(R.string.ui_segments_are_skipped_or_shown_as_you_choose), e.context.getString(R.string.ui_sponsorblock_is_off), s.sbEnabled) { e.set(K.sbEnabled, it) },
        PrefItem.Custom(e.context.getString(R.string.ui_about_sponsorblock), "crowdsourced") {
            Text(
                e.context.getString(R.string.ui_sponsorblock_is_a_crowdsourced_database_of_sponsor_segments),
                style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(horizontal = 20.dp, vertical = 4.dp),
            )
        },
        PrefItem.Group(e.context.getString(R.string.settings_group_segments)),
    )
    SbCategory.entries.forEach { cat ->
        items += PrefItem.Choice(
            e.context.getString(cat.labelRes()), actions.map { e.context.getString(it.labelRes()) }, actions.indexOf(s.sbAction(cat)),
            summary = e.context.getString(s.sbAction(cat).labelRes()), description = e.context.getString(cat.descriptionRes()), enabled = s.sbEnabled,
            leading = Color(cat.color),
        ) { e.scope.launch { e.c.settings.setSbAction(cat, actions[it]) } }
    }
    items += listOf(
        PrefItem.Group(e.context.getString(R.string.settings_group_behavior)),
        PrefItem.Toggle(e.context.getString(R.string.ui_show_skip_notifications), e.context.getString(R.string.ui_a_message_with_undo_appears_after_a_skip), e.context.getString(R.string.ui_segments_are_skipped_silently), s.sbShowToast, enabled = s.sbEnabled) { e.set(K.sbShowToast, it) },
        PrefItem.Choice(e.context.getString(R.string.ui_minimum_segment_duration), mins.map { if (it == 0f) e.context.getString(R.string.ui_no_minimum) else e.context.getString(R.string.ui_1_seconds, it.toInt()) }, mins.indexOf(s.sbMinDuration).coerceAtLeast(0), description = e.context.getString(R.string.ui_shorter_segments_are_ignored), enabled = s.sbEnabled) { e.set(K.sbMinDuration, mins[it]) },
        PrefItem.Group(e.context.getString(R.string.settings_group_contributions)),
        PrefItem.Custom(e.context.getString(R.string.ui_your_sponsorblock_stats), e.context.getString(R.string.ui_stats_time_saved)) { SponsorBlockStats(s, e) },
        PrefItem.Action(e.context.getString(R.string.ui_private_user_id), e.context.getString(R.string.ui_tap_to_copy_keep_it_secret_it_lets), Icons.Outlined.ContentCopy) { e.copy(e.context.getString(R.string.ui_private_id), s.sbUserId) },
        PrefItem.Input(e.context.getString(R.string.ui_change_private_user_id), "", e.context.getString(R.string.ui_paste_an_id_from_another_device_to_keep), e.context.getString(R.string.ui_at_least_30_characters)) { v ->
            if (v.length >= 30) e.set(K.sbUserId, v) else e.actions.toast(e.context.getString(R.string.ui_a_private_id_has_at_least_30_characters))
        },
        PrefItem.Action(e.context.getString(R.string.ui_generate_a_new_id), e.context.getString(R.string.ui_starts_fresh_stats), Icons.Outlined.Refresh, confirm = e.context.getString(R.string.ui_your_current_id_will_be_replaced_copy_it)) {
            e.set(K.sbUserId, SponsorBlock.newUserId()); e.actions.toast(e.context.getString(R.string.ui_new_sponsorblock_id_created))
        },
        PrefItem.Input(e.context.getString(R.string.ui_server), s.sbServer, s.sbServer, "https://sponsor.ajay.app") { v -> e.set(K.sbServer, v.ifBlank { AppSettings().sbServer }.trimEnd('/')) },
    )
    return items
}

private fun rydItems(s: AppSettings, e: SettingsEnv): List<PrefItem> = listOf(
    PrefItem.Toggle(e.context.getString(R.string.ui_show_dislikes), e.context.getString(R.string.ui_dislike_counts_appear_next_to_the_dislike_button), e.context.getString(R.string.ui_dislike_counts_are_hidden), s.rydEnabled) { e.set(K.rydEnabled, it) },
    PrefItem.Toggle(e.context.getString(R.string.ui_show_as_percentage), e.context.getString(R.string.ui_dislikes_show_as_a_percentage_of_votes), e.context.getString(R.string.ui_dislikes_show_as_a_number), s.rydPercentage, enabled = s.rydEnabled) { e.set(K.rydPercentage, it) },
    PrefItem.Toggle(e.context.getString(R.string.ui_dislikes_on_shorts), e.context.getString(R.string.ui_shorts_show_dislike_counts), e.context.getString(R.string.ui_shorts_show_no_dislike_count), s.rydShorts, enabled = s.rydEnabled) { e.set(K.rydShorts, it) },
    PrefItem.Custom(e.context.getString(R.string.ui_about), "returnyoutubedislike.com") {
        Text(
            e.context.getString(R.string.ui_dislike_counts_come_from_returnyoutubedislikeapi_com_they_re),
            style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(horizontal = 20.dp, vertical = 12.dp),
        )
    },
)

private fun deArrowItems(s: AppSettings, e: SettingsEnv): List<PrefItem> = listOf(
    PrefItem.Toggle(e.context.getString(R.string.ui_dearrow_titles), e.context.getString(R.string.ui_clickbait_titles_are_replaced_with_community_ones), e.context.getString(R.string.ui_original_video_titles), s.daTitles) { e.set(K.daTitles, it) },
    PrefItem.Toggle(e.context.getString(R.string.ui_dearrow_thumbnails), e.context.getString(R.string.ui_thumbnails_are_replaced_with_a_frame_from_the), e.context.getString(R.string.ui_original_thumbnails), s.daThumbnails) { e.set(K.daThumbnails, it) },
    PrefItem.Group(e.context.getString(R.string.settings_group_servers)),
    PrefItem.Input(e.context.getString(R.string.ui_api_server), s.daServer, s.daServer, "https://sponsor.ajay.app") { e.set(K.daServer, it.ifBlank { AppSettings().daServer }.trimEnd('/')) },
    PrefItem.Input(e.context.getString(R.string.ui_thumbnail_server), s.daThumbServer, s.daThumbServer, "https://dearrow-thumb.ajay.app") { e.set(K.daThumbServer, it.ifBlank { AppSettings().daThumbServer }.trimEnd('/')) },
)

private fun downloadItems(s: AppSettings, e: SettingsEnv): List<PrefItem> = listOf(
    PrefItem.Choice(e.context.getString(R.string.ui_default_quality), DL_QUALITIES.map { it.second }, qualityIndex(DL_QUALITIES, s.dlQuality), description = e.context.getString(R.string.ui_video_and_audio_are_downloaded_separately_and_joined)) { e.set(K.dlQuality, DL_QUALITIES[it].first) },
    PrefItem.Toggle(e.context.getString(R.string.ui_audio_only_by_default), e.context.getString(R.string.ui_downloads_save_just_the_audio_m4a), e.context.getString(R.string.ui_downloads_save_video_with_audio), s.dlAudioOnly) { e.set(K.dlAudioOnly, it) },
    PrefItem.Toggle(e.context.getString(R.string.ui_download_on_wi_fi_only), e.context.getString(R.string.ui_downloads_wait_for_an_unmetered_network), e.context.getString(R.string.ui_downloads_use_any_network), s.dlWifiOnly) { e.set(K.dlWifiOnly, it) },
    PrefItem.Toggle(
        e.context.getString(R.string.ui_save_to_downloads_folder), e.context.getString(R.string.ui_files_go_to_download_stream_tube_visible_to), e.context.getString(R.string.ui_files_stay_private_to_stream_tube),
        s.dlPublicFolder, enabled = Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q,
    ) { e.set(K.dlPublicFolder, it) },
    PrefItem.Action(e.context.getString(R.string.ui_open_downloads), null, Icons.AutoMirrored.Outlined.ArrowForward) { e.actions.openDownloads() },
)

private fun privacyItems(s: AppSettings, e: SettingsEnv): List<PrefItem> = listOf(
    PrefItem.Group(e.context.getString(R.string.settings_group_watch_history)),
    PrefItem.Toggle(e.context.getString(R.string.ui_save_watch_history), e.context.getString(R.string.ui_kept_on_this_device_and_in_your_youtube), e.context.getString(R.string.ui_watch_history_is_paused), s.saveWatchHistory) { e.set(K.saveWatchHistory, it) },
    PrefItem.Action(e.context.getString(R.string.ui_clear_watch_history_2), e.context.getString(R.string.ui_removes_every_watched_video_and_resume_position), Icons.Outlined.DeleteOutline, destructive = true, confirm = e.context.getString(R.string.ui_all_watch_history_will_be_deleted_this_can)) {
        e.scope.launch { e.c.library.clearHistory(); e.actions.toast(e.context.getString(R.string.ui_watch_history_cleared)) }
    },
    PrefItem.Group(e.context.getString(R.string.settings_group_search_history)),
    PrefItem.Toggle(e.context.getString(R.string.ui_save_search_history), e.context.getString(R.string.ui_searches_are_suggested_again_later), e.context.getString(R.string.ui_searches_aren_t_saved), s.saveSearchHistory) { e.set(K.saveSearchHistory, it) },
    PrefItem.Action(e.context.getString(R.string.ui_clear_search_history), null, Icons.Outlined.DeleteOutline, destructive = true, confirm = e.context.getString(R.string.ui_all_saved_searches_will_be_deleted)) {
        e.scope.launch { e.c.library.clearSearches(); e.actions.toast(e.context.getString(R.string.ui_search_history_cleared)) }
    },
    PrefItem.Custom(e.context.getString(R.string.ui_privacy), e.context.getString(R.string.ui_account_google)) {
        Text(
            e.context.getString(R.string.ui_stream_tube_has_no_account_everything_subscriptions_history),
            style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(horizontal = 20.dp, vertical = 16.dp),
        )
    },
)

private fun backupItems(e: SettingsEnv): List<PrefItem> = listOf(
    PrefItem.Group(e.context.getString(R.string.settings_group_import)),
    PrefItem.Action(e.context.getString(R.string.ui_import_subscriptions), e.context.getString(R.string.ui_google_takeout_csv_newpipe_json_freetube_opml_or), Icons.Outlined.FileDownload) { e.pickImport() },
    PrefItem.Action(e.context.getString(R.string.ui_restore_full_backup), e.context.getString(R.string.ui_subscriptions_history_playlists_and_settings), Icons.Outlined.RestartAlt) { e.pickRestore() },
    PrefItem.Group(e.context.getString(R.string.settings_group_export)),
    PrefItem.Action(e.context.getString(R.string.ui_export_subscriptions_newpipe_json), e.context.getString(R.string.ui_works_with_newpipe_libretube_tubular_and_others), Icons.Outlined.FileUpload) { e.export(ExportKind.NewPipe) },
    PrefItem.Action(e.context.getString(R.string.ui_export_subscriptions_opml), e.context.getString(R.string.ui_for_rss_readers), Icons.Outlined.FileUpload) { e.export(ExportKind.Opml) },
    PrefItem.Action(e.context.getString(R.string.ui_export_subscriptions_youtube_csv), e.context.getString(R.string.ui_the_format_of_google_takeout), Icons.Outlined.FileUpload) { e.export(ExportKind.Takeout) },
    PrefItem.Action(e.context.getString(R.string.ui_export_full_backup), e.context.getString(R.string.ui_everything_stream_tube_stores_in_one_file), Icons.Outlined.FileUpload) { e.export(ExportKind.Full) },
)

private fun networkItems(s: AppSettings, e: SettingsEnv): List<PrefItem> {
    val types = listOf("none" to e.context.getString(R.string.ui_no_proxy), "http" to "HTTP", "socks" to "SOCKS5")
    return listOf(
        PrefItem.Toggle(e.context.getString(R.string.ui_use_ipv4_only), e.context.getString(R.string.ui_new_requests_use_ipv4_turn_off_if_youtube), e.context.getString(R.string.ui_ipv4_and_ipv6_are_used), s.ipv4Only) { e.set(K.ipv4Only, it) },
        PrefItem.Group(e.context.getString(R.string.settings_group_proxy)),
        PrefItem.Choice(e.context.getString(R.string.ui_proxy_type), types.map { it.second }, idx(types, s.proxyType)) { e.set(K.proxyType, types[it].first) },
        PrefItem.Input(e.context.getString(R.string.ui_host), s.proxyHost, s.proxyHost.ifBlank { e.context.getString(R.string.ui_not_set) }, "127.0.0.1", enabled = s.proxyType != "none") { e.set(K.proxyHost, it) },
        PrefItem.Input(e.context.getString(R.string.ui_port), if (s.proxyPort > 0) s.proxyPort.toString() else "", if (s.proxyPort > 0) s.proxyPort.toString() else e.context.getString(R.string.ui_not_set), "8080", numeric = true, enabled = s.proxyType != "none") {
            e.set(K.proxyPort, it.toIntOrNull()?.coerceIn(0, 65535) ?: 0)
        },
    )
}

private fun aboutItems(s: AppSettings, e: SettingsEnv): List<PrefItem> = listOf(
    PrefItem.Custom("Stream Tube", "version") { AboutHeader() },
    PrefItem.Group(e.context.getString(R.string.settings_group_updates)),
    PrefItem.Custom(e.context.getString(R.string.ui_app_updates), e.context.getString(R.string.ui_check_update)) { UpdateStatusRow(e) },
    PrefItem.Toggle(e.context.getString(R.string.ui_check_for_updates_at_startup), e.context.getString(R.string.ui_prompts_when_a_new_android_apk_is_released), e.context.getString(R.string.ui_check_manually_from_about), s.checkUpdates) { e.set(K.checkUpdates, it) },
    PrefItem.Toggle(e.context.getString(R.string.ui_delete_apk_after_installation), e.context.getString(R.string.ui_removes_downloaded_update_apks_to_save_storage_space), e.context.getString(R.string.ui_downloaded_apks_are_kept), s.deleteApkAfterInstall) { e.set(K.deleteApkAfterInstall, it) },
    PrefItem.Group(e.context.getString(R.string.settings_group_built_with)),
    PrefItem.Action("NewPipe Extractor", e.context.getString(R.string.ui_reads_youtube_without_the_official_api_gplv3)) { e.actions.openUrl("https://github.com/TeamNewPipe/NewPipeExtractor") },
    PrefItem.Action("SponsorBlock", "sponsor.ajay.app") { e.actions.openUrl("https://sponsor.ajay.app") },
    PrefItem.Action("Return YouTube Dislike", "returnyoutubedislike.com") { e.actions.openUrl("https://returnyoutubedislike.com") },
    PrefItem.Action("DeArrow", "dearrow.ajay.app") { e.actions.openUrl("https://dearrow.ajay.app") },
    PrefItem.Action("Jetpack Compose, Media3 (ExoPlayer), Room, Coil, OkHttp", e.context.getString(R.string.ui_apache_license_2_0)) {},
    PrefItem.Group(e.context.getString(R.string.settings_group_reset)),
    PrefItem.Action(e.context.getString(R.string.ui_reset_all_settings), e.context.getString(R.string.ui_subscriptions_history_and_playlists_are_kept), Icons.Outlined.RestartAlt, destructive = true, confirm = e.context.getString(R.string.ui_every_setting_goes_back_to_its_default_your)) {
        e.scope.launch {
            val id = e.c.settings.current.sbUserId
            e.c.settings.resetAll()
            e.c.settings.set(K.sbUserId, id)
            e.actions.toast(e.context.getString(R.string.ui_settings_reset))
        }
    },
)

// ------------------------------------------------------------------ custom rows

@Composable
private fun AboutHeader() {
    Column(Modifier.fillMaxWidth().padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        AppLogo()
        Spacer(Modifier.height(10.dp))
        Text(appText(R.string.ui_version_1, BuildConfig.VERSION_NAME), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.height(4.dp))
        Text(appText(R.string.ui_a_private_youtube_client_no_ads_no_account), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    }
}

@Composable
private fun UpdateStatusRow(e: SettingsEnv) {
    val state by e.c.updater.state.collectAsState()
    UpdateStatusRow(state, onCheck = { e.c.updater.checkForUpdate(manual = true) }, onUpdate = { e.c.updater.openDialog() })
}

@Composable
internal fun UpdateStatusRow(state: com.streamtube.app.data.update.UpdateState, onCheck: () -> Unit, onUpdate: () -> Unit) {
    val idleText = appText(R.string.ui_check_github_releases_for_a_newer_apk)
    val currentText = appText(R.string.ui_you_have_the_latest_version_1, BuildConfig.VERSION_NAME)
    val subtitle = when (val st = state) {
        com.streamtube.app.data.update.UpdateState.Idle -> idleText
        com.streamtube.app.data.update.UpdateState.Checking -> appText(R.string.ui_checking)
        com.streamtube.app.data.update.UpdateState.UpToDate -> currentText
        is com.streamtube.app.data.update.UpdateState.Available -> appText(R.string.ui_version_1_is_available, st.release.version)
        is com.streamtube.app.data.update.UpdateState.Downloading -> appText(R.string.ui_downloading_1_2, (st.progress * 100).toInt())
        is com.streamtube.app.data.update.UpdateState.ReadyToInstall -> appText(R.string.ui_version_1_ready_to_install, st.release.version)
        is com.streamtube.app.data.update.UpdateState.Error -> st.message
    }
    val measurer = rememberTextMeasurer()
    val labelStyle = MaterialTheme.typography.labelLarge
    val padding = ButtonDefaults.TextButtonContentPadding
    val slotWidth = with(LocalDensity.current) {
        maxOf(measurer.measure(appText(R.string.ui_check), labelStyle).size.width, measurer.measure(appText(R.string.ui_update), labelStyle).size.width).toDp()
    } + padding.calculateLeftPadding(androidx.compose.ui.unit.LayoutDirection.Ltr) + padding.calculateRightPadding(androidx.compose.ui.unit.LayoutDirection.Ltr)
    val actionSlot = Modifier.width(maxOf(ButtonDefaults.MinWidth, slotWidth))
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(appText(R.string.ui_updates), style = MaterialTheme.typography.bodyLarge)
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
                TextButton(onClick = onUpdate, modifier = actionSlot) { Text(appText(R.string.ui_update)) }
            }
            com.streamtube.app.data.update.UpdateState.Checking,
            is com.streamtube.app.data.update.UpdateState.Downloading -> {
                Box(actionSlot.height(48.dp), contentAlignment = Alignment.Center) {
                    Spinner(Modifier.size(20.dp), strokeWidth = 2.dp)
                }
            }
            else -> {
                TextButton(onClick = onCheck, modifier = actionSlot) { Text(appText(R.string.ui_check)) }
            }
        }
    }
}

@Composable
private fun CaptionPreview(s: AppSettings) {
    val align = com.streamtube.app.ui.screens.watch.normalizeCaptionAlign(s.captionAlign)
    Box(
        Modifier.padding(horizontal = 20.dp, vertical = 8.dp).fillMaxWidth().height(120.dp).clip(RoundedCornerShape(12.dp))
            .background(androidx.compose.ui.graphics.Brush.linearGradient(listOf(Color(0xFF3A4A5A), Color(0xFF1B2530)))),
        contentAlignment = when (align) {
            "left" -> Alignment.BottomStart
            "right" -> Alignment.BottomEnd
            else -> Alignment.BottomCenter
        },
    ) {
        Text(
            appText(R.string.ui_captions_look_like_this),
            color = Color.White,
            fontSize = MaterialTheme.typography.bodyLarge.fontSize * s.captionScale,
            textAlign = when (align) {
                "left" -> androidx.compose.ui.text.style.TextAlign.Start
                "right" -> androidx.compose.ui.text.style.TextAlign.End
                else -> androidx.compose.ui.text.style.TextAlign.Center
            },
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
        Text(appText(R.string.ui_blocked_keywords), style = MaterialTheme.typography.bodyLarge)
        Text(appText(R.string.ui_videos_whose_title_or_channel_contains_one_of), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.height(8.dp))
        OutlinedTextField(
            text, { text = it }, singleLine = true, placeholder = { Text(appText(R.string.ui_add_a_keyword)) },
            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done), keyboardActions = KeyboardActions(onDone = { add() }),
            trailingIcon = { TextButton(onClick = { add() }, enabled = text.isNotBlank()) { Text(appText(R.string.ui_add)) } },
            modifier = Modifier.fillMaxWidth(),
        )
        if (s.blockedKeywords.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(top = 8.dp)) {
            s.blockedKeywords.sorted().forEach { k ->
                InputChip(
                    selected = false, onClick = { e.set(K.blockedKeywords, s.blockedKeywords - k) }, label = { Text(k) },
                    trailingIcon = { Icon(Icons.Outlined.Close, appText(R.string.ui_remove_1, k), Modifier.size(16.dp)) },
                )
            }
        }
    }
}

@Composable
private fun BlockedChannels(e: SettingsEnv) {
    val blocked by e.c.library.blocked.collectAsState(emptyList())
    Column(Modifier.fillMaxWidth().padding(vertical = 8.dp)) {
        Text(appText(R.string.ui_blocked_channels), style = MaterialTheme.typography.bodyLarge, modifier = Modifier.padding(horizontal = 20.dp))
        Text(
            if (blocked.isEmpty()) appText(R.string.ui_block_channels_from_a_video_s_menu_or) else appText(R.string.ui_their_videos_are_hidden_everywhere),
            style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.padding(horizontal = 20.dp),
        )
        blocked.forEach { b ->
            Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(b.name, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f).clickable { e.actions.openChannel(b.url, b.name) }.padding(vertical = 12.dp))
                TextButton(onClick = { e.scope.launch { e.c.library.unblock(b.url) } }) { Text(appText(R.string.ui_unblock)) }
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
            s.sbUserId.isBlank() -> Text(appText(R.string.ui_no_id_yet), style = MaterialTheme.typography.bodyMedium)
            r == null -> Row(verticalAlignment = Alignment.CenterVertically) {
                Spinner(Modifier.size(18.dp), strokeWidth = 2.dp); Spacer(Modifier.width(10.dp))
                Text(appText(R.string.ui_loading_your_stats), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            r.isFailure -> Row(verticalAlignment = Alignment.CenterVertically) {
                Text(appText(R.string.ui_couldn_t_load_stats), style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
                TextButton(onClick = { reload++ }) { Text(appText(R.string.ui_retry)) }
            }
            else -> {
                val u = r.getOrThrow()
                if (u.segmentCount == 0) Text(appText(R.string.ui_no_submissions_yet_for_this_id_segments_you), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                else Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    StatTile(appText(R.string.ui_segments), u.segmentCount.toString(), Modifier.weight(1f))
                    StatTile(appText(R.string.ui_skips_by_others), Format.compact(LocalResources.current, u.viewCount), Modifier.weight(1f))
                    StatTile(appText(R.string.ui_time_saved), "${(u.minutesSaved / 60).let { if (it >= 1) "%.1f h".format(it) else "${u.minutesSaved.toInt()} min" }}", Modifier.weight(1f))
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
            busy = appText(R.string.ui_importing)
            val msg = runCatching { importSubscriptions(c, context, uri) }.getOrElse { appText(R.string.ui_import_failed_1, it.message ?: it::class.java.simpleName) }
            busy = null
            actions.toast(msg)
        }
    }
    val restoreLauncher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) scope.launch {
            busy = appText(R.string.ui_restoring)
            val msg = runCatching {
                val text = readText(context, uri)
                if (SubscriptionFormats.detect(text) != SubscriptionFormats.Format.StreamTube) error(appText(R.string.ui_this_isn_t_a_streamtube_backup))
                val r = FullBackup.restore(text, c.db, c.settings)
                appText(R.string.ui_restored_1_new_subscriptions_2_history_entries_and, r.subscriptions, r.history, r.playlists)
            }.getOrElse { appText(R.string.ui_restore_failed_1, it.message ?: it::class.java.simpleName) }
            busy = null
            actions.toast(msg)
        }
    }
    val exportLauncher = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("*/*")) { uri ->
        val kind = pendingExport
        pendingExport = null
        if (uri != null && kind != null) scope.launch {
            busy = appText(R.string.ui_exporting)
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
                if (kind == ExportKind.Full) appText(R.string.ui_backup_saved) else appText(R.string.ui_exported_1_subscriptions, subs.size)
            }.getOrElse { appText(R.string.ui_export_failed_1, it.message ?: it::class.java.simpleName) }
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
        Spinner(Modifier.size(18.dp), strokeWidth = 2.dp, color = MaterialTheme.colorScheme.inverseOnSurface)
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
    val format = SubscriptionFormats.detect(text) ?: error(appText(R.string.ui_unrecognised_file))
    val subs = withContext(Dispatchers.Default) { SubscriptionFormats.parse(text, format) }
    if (subs.isEmpty()) return appText(R.string.ui_no_youtube_channels_found_in_this_1_file, format.label)
    val added = c.library.importSubscriptions(subs)
    if (added > 0) c.scope.launch { runCatching { c.feed.refresh() } }
    return appText(R.string.ui_imported_1_new_of_2_channels_from_3, added, subs.size, format.label)
}


private val SPEEDS = listOf(0.25f, 0.5f, 0.75f, 1f, 1.25f, 1.5f, 1.75f, 2f, 2.5f, 3f)
private val HOLD_SPEEDS = listOf(1.5f, 2f, 2.5f, 3f, 4f)
private val CAPTION_SIZES = listOf(0.5f, 0.75f, 1f, 1.25f, 1.5f, 1.75f, 2f)
private val CAPTION_ALIGNS = listOf("left", "center", "right")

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
