package com.aryantyagi.pixelmirror

import android.content.Context
import android.content.Intent
import androidx.core.content.FileProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream

data class ApkReleaseInfo(
    val latestVersion: String,
    val updateAvailable: Boolean,
    val releaseNotes: String,
    val apkDownloadUrl: String?
)

object OtaUpdater {
    private val client = OkHttpClient()

    suspend fun checkLatestRelease(
        ownerRepo: String,
        currentVersion: String
    ): Result<ApkReleaseInfo> = withContext(Dispatchers.IO) {
        try {
            val url = "https://api.github.com/repos/$ownerRepo/releases/latest"
            val req = Request.Builder()
                .url(url)
                .header("User-Agent", "PixelMirrorCompanion-Android")
                .build()

            client.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) {
                    return@withContext Result.failure(Exception("GitHub API ${resp.code}"))
                }
                val body = resp.body?.string() ?: throw Exception("Empty body")
                val json = JSONObject(body)
                val latestTag = json.getString("tag_name").removePrefix("v")
                val notes = json.optString("body", "")
                val assets = json.optJSONArray("assets")

                var apkUrl: String? = null
                if (assets != null) {
                    for (i in 0 until assets.length()) {
                        val asset = assets.getJSONObject(i)
                        if (asset.getString("name").endsWith(".apk", ignoreCase = true)) {
                            apkUrl = asset.getString("browser_download_url")
                            break
                        }
                    }
                }

                Result.success(
                    ApkReleaseInfo(
                        latestVersion = latestTag,
                        updateAvailable = latestTag != currentVersion.removePrefix("v"),
                        releaseNotes = notes,
                        apkDownloadUrl = apkUrl
                    )
                )
            }
        } catch (e: Exception) {
            Result.failure(e)
        }
    }

    suspend fun downloadAndInstallApk(
        context: Context,
        downloadUrl: String,
        onProgress: (Float) -> Unit
    ): Result<Unit> = withContext(Dispatchers.IO) {
        try {
            val updatesDir = File(context.cacheDir, "updates").apply { mkdirs() }
            val apkFile = File(updatesDir, "pixel-mirror-update.apk")

            val req = Request.Builder().url(downloadUrl).build()
            client.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) throw Exception("Download HTTP ${resp.code}")
                val body = resp.body ?: throw Exception("No body")
                val total = body.contentLength().coerceAtLeast(1L)

                body.byteStream().use { input ->
                    FileOutputStream(apkFile).use { output ->
                        val buffer = ByteArray(8192)
                        var downloaded = 0L
                        while (true) {
                            val read = input.read(buffer)
                            if (read == -1) break
                            output.write(buffer, 0, read)
                            downloaded += read
                            onProgress((downloaded.toFloat() / total.toFloat()).coerceIn(0f, 1f))
                        }
                    }
                }
            }

            val uri = FileProvider.getUriForFile(
                context,
                "${context.packageName}.fileprovider",
                apkFile
            )
            val installIntent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "application/vnd.android.package-archive")
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(installIntent)
            Result.success(Unit)
        } catch (e: Exception) {
            Result.failure(e)
        }
    }
}
