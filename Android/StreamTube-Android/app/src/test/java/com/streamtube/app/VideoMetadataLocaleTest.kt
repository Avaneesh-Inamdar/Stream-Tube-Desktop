package com.streamtube.app

import android.content.Context
import android.content.res.Configuration
import androidx.test.core.app.ApplicationProvider
import com.streamtube.app.util.Format
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import java.util.Locale

@RunWith(RobolectricTestRunner::class)
class VideoMetadataLocaleTest {
    private fun resources(language: String) = ApplicationProvider.getApplicationContext<Context>().let { ctx ->
        ctx.createConfigurationContext(Configuration(ctx.resources.configuration).apply { setLocale(Locale.forLanguageTag(language)) }).resources
    }

    @Test fun countersUseTheAppLocale() {
        val ru = resources("ru")
        val en = resources("en")
        assertEquals("1 просмотр", Format.views(ru, 1))
        assertEquals("22 просмотра", Format.views(ru, 22))
        assertEquals("11 просмотров", Format.views(ru, 11))
        org.junit.Assert.assertTrue(Format.views(ru, 1001).endsWith(" просмотров"))
        assertEquals("1 view", Format.views(en, 1))
        assertEquals("2 subscribers", Format.subscribers(en, 2))
        assertEquals("Смотрят: 2", Format.watching(ru, 2))
        assertEquals("", Format.views(ru, -1))
    }

    @Test fun relativeTimeLocalizesTimestampsAndRecognizedServerFallbacks() {
        val now = 40L * 86_400_000
        assertEquals("2 дня назад", Format.uploadTime(resources("ru"), now - 2 * 86_400_000, null, now))
        assertEquals("5 дней назад", Format.uploadTime(resources("ru"), null, "5 days ago", now))
        assertEquals("2 days ago", Format.uploadTime(resources("en"), null, "2 дня назад", now))
        assertEquals("Premiere", Format.uploadTime(resources("ru"), null, "Premiere", now))
    }
}
