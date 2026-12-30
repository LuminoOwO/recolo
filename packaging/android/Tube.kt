package io.github.luminoowo.recolo

import android.app.Dialog
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.pm.ActivityInfo
import android.graphics.Color
import android.net.Uri
import android.os.Bundle
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat

// YouTube's player in a window over the board. It gets a WebView of its own: everything inside
// Recolo's page, frames too, could call window.RecoloAndroid, and YouTube has no business there.
class Tube(private val activity: MainActivity, private val id: String, private val start: Int, private val name: String) :
  Dialog(activity, android.R.style.Theme_Black_NoTitleBar_Fullscreen) {
  private lateinit var web: WebView
  private lateinit var root: FrameLayout
  private var full: View? = null
  private var fullDone: WebChromeClient.CustomViewCallback? = null
  private val turned = activity.requestedOrientation

  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    val dp = activity.resources.displayMetrics.density
    web = WebView(activity).apply {
      setBackgroundColor(Color.BLACK)
      settings.javaScriptEnabled = true
      settings.domStorageEnabled = true
      settings.mediaPlaybackRequiresUserGesture = false
      webViewClient = object : WebViewClient() {
        // Links in the player (its title, "Watch on YouTube") go to the YouTube app or the browser.
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
          if (!request.isForMainFrame) return false
          if (request.hasGesture()) show(request.url)
          return true
        }
      }
      webChromeClient = object : WebChromeClient() {
        override fun onShowCustomView(view: View, callback: CustomViewCallback) = enterFull(view, callback)
        override fun onHideCustomView() = leaveFull()
      }
    }
    fun button(label: String, what: String, run: () -> Unit) = Button(activity, null, android.R.attr.borderlessButtonStyle).apply {
      text = label
      contentDescription = what
      isAllCaps = false
      minWidth = 0
      minimumWidth = 0
      setTextColor(Color.WHITE)
      setOnClickListener { run() }
    }
    val bar = LinearLayout(activity).apply {
      gravity = Gravity.CENTER_VERTICAL
      setPadding((16 * dp).toInt(), 0, (4 * dp).toInt(), 0)
      addView(TextView(activity).apply {
        text = name
        setTextColor(Color.WHITE)
        maxLines = 1
        ellipsize = TextUtils.TruncateAt.END
      }, LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f))
      addView(button("Open in YouTube", "Open in YouTube") {
        show(Uri.parse("https://www.youtube.com/watch?v=$id" + if (start > 0) "&t=${start}s" else ""))
      })
      addView(button("✕", "Close") { dismiss() })
    }
    root = FrameLayout(activity).apply {
      setBackgroundColor(Color.BLACK)
      addView(LinearLayout(activity).apply {
        orientation = LinearLayout.VERTICAL
        addView(bar, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        addView(web, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
      }, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
    }
    setContentView(root)
    window?.let {
      it.setLayout(MATCH_PARENT, MATCH_PARENT)
      it.clearFlags(WindowManager.LayoutParams.FLAG_FULLSCREEN)
      it.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
      WindowCompat.setDecorFitsSystemWindows(it, false)
    }
    // Clear of the status bar, the camera and the gesture bar, except in fullscreen.
    ViewCompat.setOnApplyWindowInsetsListener(root) { _, all ->
      val i = all.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout())
      root.getChildAt(0).setPadding(i.left, i.top, i.right, i.bottom)
      all
    }
    // YouTube wants to know which app its player runs in: an address made of the app's id.
    web.loadDataWithBaseURL(
      "https://${activity.packageName}/",
      """<!doctype html><meta name="viewport" content="width=device-width"><meta name="referrer" content="strict-origin-when-cross-origin">
        <style>html,body{margin:0;height:100%;background:#000;overflow:hidden}iframe{display:block;width:100%;height:100%;border:0}</style>
        <iframe src="https://www.youtube-nocookie.com/embed/$id?autoplay=1&amp;playsinline=1&amp;rel=0&amp;start=$start" allow="autoplay; fullscreen; encrypted-media" allowfullscreen></iframe>""",
      "text/html", "utf-8", null,
    )
    setOnDismissListener {
      leaveFull()
      activity.tube = null
      web.destroy()
    }
  }

  private fun show(url: Uri) {
    if (url.scheme != "https" && url.scheme != "http") return
    try {
      activity.startActivity(Intent(Intent.ACTION_VIEW, url))
    } catch (_: ActivityNotFoundException) {
    }
  }

  private fun enterFull(view: View, done: WebChromeClient.CustomViewCallback) {
    if (full != null) return done.onCustomViewHidden()
    full = view
    fullDone = done
    view.setBackgroundColor(Color.BLACK)
    root.addView(view, FrameLayout.LayoutParams(MATCH_PARENT, MATCH_PARENT))
    activity.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_SENSOR
    bars(false)
  }

  private fun leaveFull() {
    val view = full ?: return
    full = null
    root.removeView(view)
    fullDone?.onCustomViewHidden()
    fullDone = null
    activity.requestedOrientation = turned
    bars(true)
  }

  private fun bars(on: Boolean) {
    val c = WindowCompat.getInsetsController(window ?: return, root)
    c.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
    if (on) c.show(WindowInsetsCompat.Type.systemBars()) else c.hide(WindowInsetsCompat.Type.systemBars())
  }

  fun pause() = web.onPause()
  fun resume() = web.onResume()

  @Deprecated("Deprecated in Java")
  override fun onBackPressed() {
    if (full != null) leaveFull() else dismiss()
  }
}
