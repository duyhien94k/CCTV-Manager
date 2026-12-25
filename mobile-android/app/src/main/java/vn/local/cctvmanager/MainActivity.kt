package vn.local.cctvmanager

import android.annotation.SuppressLint
import android.graphics.Color
import android.os.Bundle
import android.webkit.JavascriptInterface
import android.webkit.WebChromeClient
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.appcompat.app.AppCompatActivity

class MainActivity : AppCompatActivity() {

    private lateinit var webView: WebView
    private lateinit var sadpEngine: NativeSadpEngine

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.statusBarColor = Color.parseColor("#0c1425")
        window.navigationBarColor = Color.parseColor("#0c1425")
        sadpEngine = NativeSadpEngine(this)

        webView = WebView(this)
        setContentView(webView)

        webView.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            mediaPlaybackRequiresUserGesture = false
            mixedContentMode = WebSettings.MIXED_CONTENT_ALWAYS_ALLOW
            allowFileAccess = true
        }
        webView.webViewClient = WebViewClient()
        webView.webChromeClient = WebChromeClient()
        webView.addJavascriptInterface(AndroidBridge(), "AndroidBridge")
        webView.loadUrl("file:///android_asset/index.html")
    }

    override fun onBackPressed() {
        if (webView.canGoBack()) {
            webView.goBack()
        } else {
            super.onBackPressed()
        }
    }

    inner class AndroidBridge {
        @JavascriptInterface
        fun sadpDiscover(): String = sadpEngine.discoverJson()

        @JavascriptInterface
        fun sadpModifyIp(
            mac: String,
            newIp: String,
            mask: String,
            gw: String,
            httpPort: Int,
            dhcp: Boolean,
            password: String
        ): String = sadpEngine.modifySadpIp(mac, newIp, mask, gw, httpPort, dhcp, password)

        @JavascriptInterface
        fun sadpActivate(mac: String, newPassword: String): String =
            sadpEngine.activateSadpDevice(mac, newPassword)

        @JavascriptInterface
        fun scanPorts(host: String): String = sadpEngine.scanPortsJson(host)

        @JavascriptInterface
        fun switchTsOverview(ip: String, port: Int, user: String, pass: String): String =
            NativeDeviceClient.switchTsOverviewJson(ip, port, user, pass)

        @JavascriptInterface
        fun nvrSetNtp(brand: String, ip: String, port: Int, user: String, pass: String, ntpHost: String, intervalMin: Int): String =
            NativeDeviceClient.nvrSetNtpJson(brand, ip, port, user, pass, ntpHost, intervalMin)

        @JavascriptInterface
        fun nvrGetHdd(brand: String, ip: String, port: Int, user: String, pass: String): String =
            NativeDeviceClient.nvrGetHddJson(brand, ip, port, user, pass)

        @JavascriptInterface
        fun dhipModifyIp(mac: String, newIp: String, mask: String, gw: String, httpPort: Int, dhcp: Boolean, user: String, pass: String): String =
            sadpEngine.modifyDhipIp(mac, newIp, mask, gw, httpPort, dhcp, user, pass)

        @JavascriptInterface
        fun nvrGetDdns(brand: String, ip: String, port: Int, user: String, pass: String): String =
            NativeDeviceClient.nvrGetDdnsJson(brand, ip, port, user, pass)

        @JavascriptInterface
        fun nvrGetXvrChannels(ip: String, port: Int, user: String, pass: String): String =
            NativeDeviceClient.nvrGetXvrChannelsJson(ip, port, user, pass)

        @JavascriptInterface
        fun nvrSetXvrMode(ip: String, port: Int, user: String, pass: String, channel: Int, mode: String): String =
            NativeDeviceClient.nvrSetXvrModeJson(ip, port, user, pass, channel, mode)

        @JavascriptInterface
        fun nvrGetP2p(brand: String, ip: String, port: Int, user: String, pass: String): String =
            NativeDeviceClient.nvrGetP2pJson(brand, ip, port, user, pass)

        @JavascriptInterface
        fun nvrSetDdns(brand: String, ip: String, port: Int, user: String, pass: String, enabled: Boolean, provider: String, hostname: String, ddnsUser: String, ddnsPass: String): String =
            NativeDeviceClient.nvrSetDdnsJson(brand, ip, port, user, pass, enabled, provider, hostname, ddnsUser, ddnsPass)

        @JavascriptInterface
        fun nvrSetOsd(brand: String, ip: String, port: Int, user: String, pass: String, channel: Int, name: String): String =
            NativeDeviceClient.nvrSetOsdJson(brand, ip, port, user, pass, channel, name)

        @JavascriptInterface
        fun nvrMuteBuzzer(brand: String, ip: String, port: Int, user: String, pass: String): String =
            NativeDeviceClient.nvrMuteBuzzerJson(brand, ip, port, user, pass)

        @JavascriptInterface
        fun nvrGetEncode(brand: String, ip: String, port: Int, user: String, pass: String, channel: Int): String =
            NativeDeviceClient.nvrGetEncodeJson(brand, ip, port, user, pass, channel)

        @JavascriptInterface
        fun nvrGetLogs(brand: String, ip: String, port: Int, user: String, pass: String): String =
            NativeDeviceClient.nvrGetLogsJson(brand, ip, port, user, pass)

        @JavascriptInterface
        fun appVersion(): String =
            packageManager.getPackageInfo(packageName, 0).versionName ?: ""

        @JavascriptInterface
        fun checkForUpdate() {
            Thread {
                val json = AppUpdater.checkJson(appVersion())
                runOnUiThread {
                    webView.evaluateJavascript(
                        "window.onUpdateCheck && window.onUpdateCheck($json)", null
                    )
                }
            }.start()
        }

        @JavascriptInterface
        fun installUpdate(assetUrl: String, sha256: String) {
            Thread {
                val msg = AppUpdater.downloadAndInstall(this@MainActivity, assetUrl, sha256)
                runOnUiThread {
                    webView.evaluateJavascript(
                        "window.onUpdateInstall && window.onUpdateInstall(${org.json.JSONObject.quote(msg)})",
                        null
                    )
                }
            }.start()
        }

        @JavascriptInterface
        fun openServerUrl(url: String) {
            runOnUiThread { webView.loadUrl(url) }
        }
    }
}
