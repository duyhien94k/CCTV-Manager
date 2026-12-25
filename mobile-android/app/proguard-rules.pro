# Keep the WebView JS bridge: methods are called by name from the bundled
# web UI, so R8 must not rename or strip them.
-keepclassmembers class vn.local.cctvmanager.MainActivity$AndroidBridge {
    @android.webkit.JavascriptInterface <methods>;
}
-keep class vn.local.cctvmanager.MainActivity { *; }
