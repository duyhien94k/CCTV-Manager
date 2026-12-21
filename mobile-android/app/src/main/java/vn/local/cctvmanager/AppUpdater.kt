package vn.local.cctvmanager

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

/**
 * In-app update against GitHub Releases. Metadata only from the GitHub API
 * for this repository, APK only from this repository's release download
 * URLs, SHA-256 verified when the release publishes SHA256SUMS.txt.
 */
object AppUpdater {
    private const val RELEASES_API =
        "https://api.github.com/repos/duyhien94k/CCTV-Manager/releases/latest"
    private const val DOWNLOAD_PREFIX =
        "https://github.com/duyhien94k/CCTV-Manager/releases/download/"

    private fun get(url: String): String {
        val conn = URL(url).openConnection() as HttpURLConnection
        conn.setRequestProperty("User-Agent", "CCTV-Manager-Android")
        conn.setRequestProperty("Accept", "application/vnd.github+json")
        conn.connectTimeout = 15000
        conn.readTimeout = 30000
        return conn.inputStream.bufferedReader().use { it.readText() }
    }

    private fun parseVersion(v: String): List<Int> =
        v.trim().trimStart('v').split('.', '-', '+').map { it.toIntOrNull() ?: 0 }

    private fun isNewer(latest: String, current: String): Boolean {
        val a = parseVersion(latest)
        val b = parseVersion(current)
        for (i in 0 until maxOf(a.size, b.size)) {
            val x = a.getOrElse(i) { 0 }
            val y = b.getOrElse(i) { 0 }
            if (x != y) return x > y
        }
        return false
    }

    /** Returns a JSON string describing the latest release. Runs on a worker thread. */
    fun checkJson(currentVersion: String): String {
        return try {
            val rel = JSONObject(get(RELEASES_API))
            val latest = rel.optString("tag_name").trimStart('v')
            val assets = rel.optJSONArray("assets")
            var apkUrl = ""
            var apkName = ""
            var sumsUrl = ""
            if (assets != null) {
                for (i in 0 until assets.length()) {
                    val a = assets.optJSONObject(i) ?: continue
                    val name = a.optString("name")
                    if (name.endsWith(".apk")) {
                        apkName = name
                        apkUrl = a.optString("browser_download_url")
                    }
                    if (name == "SHA256SUMS.txt") {
                        sumsUrl = a.optString("browser_download_url")
                    }
                }
            }
            var sha = ""
            if (sumsUrl.startsWith(DOWNLOAD_PREFIX) && apkName.isNotEmpty()) {
                runCatching {
                    for (line in get(sumsUrl).lines()) {
                        val parts = line.trim().split(Regex("\\s+"))
                        if (parts.size >= 2 && parts[1].trimStart('*') == apkName) {
                            sha = parts[0].lowercase()
                        }
                    }
                }
            }
            JSONObject()
                .put("ok", true)
                .put("current_version", currentVersion)
                .put("latest_version", latest)
                .put("update_available", isNewer(latest, currentVersion))
                .put("release_url", rel.optString("html_url"))
                .put("release_notes", rel.optString("body"))
                .put("asset_name", apkName)
                .put("asset_url", apkUrl)
                .put("sha256", sha)
                .toString()
        } catch (e: Exception) {
            JSONObject().put("ok", false).put("error", e.message ?: "Lỗi kiểm tra cập nhật").toString()
        }
    }

    /** Download the APK, verify hash, open the system installer. Worker thread. */
    fun downloadAndInstall(activity: Activity, assetUrl: String, sha256: String): String {
        if (!assetUrl.startsWith(DOWNLOAD_PREFIX)) {
            return "Địa chỉ tải không thuộc kho phát hành chính thức"
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
            !activity.packageManager.canRequestPackageInstalls()
        ) {
            val intent = Intent(
                Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                Uri.parse("package:${activity.packageName}")
            )
            activity.runOnUiThread { activity.startActivity(intent) }
            return "Hãy cho phép cài ứng dụng từ CCTV Manager rồi bấm cập nhật lại"
        }
        return try {
            val conn = URL(assetUrl).openConnection() as HttpURLConnection
            conn.setRequestProperty("User-Agent", "CCTV-Manager-Android")
            conn.connectTimeout = 15000
            conn.readTimeout = 120000
            val bytes = conn.inputStream.use { it.readBytes() }
            if (sha256.length == 64) {
                val actual = MessageDigest.getInstance("SHA-256").digest(bytes)
                    .joinToString("") { "%02x".format(it) }
                if (actual != sha256.lowercase()) {
                    return "File APK không khớp mã SHA-256 của bản phát hành, đã huỷ cài đặt"
                }
            }
            val dir = File(activity.cacheDir, "update").apply { mkdirs() }
            val apk = File(dir, "CCTV-Manager-Android.apk")
            apk.writeBytes(bytes)
            val uri = FileProvider.getUriForFile(
                activity, "${activity.packageName}.fileprovider", apk
            )
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "application/vnd.android.package-archive")
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            activity.runOnUiThread { activity.startActivity(intent) }
            "Đã tải xong, đang mở trình cài đặt"
        } catch (e: Exception) {
            "Tải bản cập nhật thất bại: ${e.message}"
        }
    }
}
