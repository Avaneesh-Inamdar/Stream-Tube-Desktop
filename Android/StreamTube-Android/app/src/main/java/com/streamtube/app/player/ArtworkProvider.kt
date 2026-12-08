package com.streamtube.app.player

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import java.io.File
import java.io.FileNotFoundException
import java.net.HttpURLConnection
import java.net.URL

/**
 * Serves the thumbnails shown in Android Auto's lists. The car's screen only reads content://
 * images, so this fetches YouTube's (and only YouTube's) thumbnail and keeps it in the cache.
 */
class ArtworkProvider : ContentProvider() {
    override fun onCreate() = true

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        val url = uri.getQueryParameter("u") ?: throw FileNotFoundException("No image")
        val host = runCatching { Uri.parse(url).host }.getOrNull().orEmpty()
        if (!url.startsWith("https://") || ALLOWED_HOSTS.none { host == it || host.endsWith(".$it") }) throw FileNotFoundException("Not a YouTube image")
        val dir = File(context!!.cacheDir, "artwork").apply { mkdirs() }
        val file = File(dir, Integer.toHexString(url.hashCode()) + ".img")
        if (!file.exists() || file.length() == 0L) {
            val tmp = File(dir, file.name + ".part")
            try {
                val conn = URL(url).openConnection() as HttpURLConnection
                conn.connectTimeout = 10_000
                conn.readTimeout = 15_000
                conn.inputStream.use { input -> tmp.outputStream().use { input.copyTo(it) } }
                tmp.renameTo(file)
            } catch (e: Exception) {
                tmp.delete()
                throw FileNotFoundException("Couldn't load the image: ${e.message}")
            }
        }
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
    }

    override fun getType(uri: Uri) = "image/jpeg"
    override fun query(uri: Uri, projection: Array<out String>?, selection: String?, selectionArgs: Array<out String>?, sortOrder: String?): Cursor? = null
    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<out String>?) = 0
    override fun update(uri: Uri, values: ContentValues?, selection: String?, selectionArgs: Array<out String>?) = 0

    companion object {
        private val ALLOWED_HOSTS = listOf("ytimg.com", "ggpht.com", "googleusercontent.com")

        fun uriFor(context: Context, imageUrl: String): Uri = Uri.Builder()
            .scheme("content").authority(context.packageName + ".artwork")
            .appendPath("image").appendQueryParameter("u", imageUrl)
            .build()
    }
}
