package com.yova.vedora

import android.content.Intent
import android.graphics.Color
import android.os.Bundle
import android.view.View
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  private var page: WebView? = null

  // Tauri wires Back to the first screen it is given only, so one Android made anew would close instead
  private val goBack = object : OnBackPressedCallback(false) {
    override fun handleOnBackPressed() {
      page?.goBack()
    }
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    // Before the web view is made, or it would open in the device's colours and then change
    Theme.restore(this)
    enableEdgeToEdge(SystemBarStyle.dark(Color.TRANSPARENT), SystemBarStyle.dark(Color.TRANSPARENT))
    // A screen made anew carries the intent of the one before it, which has been answered
    if (savedInstanceState == null) Incoming.receive(this, intent)
    super.onCreate(savedInstanceState)

    // The pages keep clear of the system's bars, the cutout and the keyboard, on navy
    val content = findViewById<View>(android.R.id.content)
    content.setBackgroundColor(getColor(R.color.vedora_navy))
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      val clear = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime()
      )
      view.setPadding(clear.left, clear.top, clear.right, clear.bottom)
      WindowInsetsCompat.CONSUMED
    }
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    page = webView
    onBackPressedDispatcher.addCallback(this, goBack)
  }

  override fun onWebViewHistoryChanged(webView: WebView) {
    super.onWebViewHistoryChanged(webView)
    goBack.isEnabled = webView.canGoBack()
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    Incoming.receive(this, intent)
    // The shell asks when it starts, and has long since started
    page?.evaluateJavascript("dispatchEvent(new Event('vedora-incoming'))", null)
  }
}
