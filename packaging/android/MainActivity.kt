package io.github.luminoowo.recolo

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.OpenableColumns
import android.util.Log
import android.webkit.JavascriptInterface
import android.webkit.MimeTypeMap
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.content.FileProvider
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

// Recolo's main activity (replaces the one `tauri android init` writes; see scripts/android-patch.py).
// Besides starting the app it takes things shared from other apps (links, text, pictures, videos,
// files): each share is written to filesDir/share-inbox as <time>.json, with the shared files copied
// next to it, and the page picks them up through the take_shared command.
class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    if (savedInstanceState == null) {
      keepShared(intent)
      keepOpen(intent)
    }
  }

  private var page: WebView? = null
  var tube: Tube? = null
  /** The speech window was opened from the page: tell it when we're back. */
  var listened = false

  override fun onPause() {
    tube?.pause()
    super.onPause()
  }

  override fun onResume() {
    super.onResume()
    tube?.resume()
    if (listened) {
      listened = false
      page?.evaluateJavascript("window.dispatchEvent(new Event('recolo-voice'))", null)
    }
  }

  override fun onStop() {
    super.onStop()
    // The homescreen shows what was changed; once more in case something was still being saved.
    Widgets.refresh(this)
    window.decorView.postDelayed({ Widgets.refresh(this) }, 2500)
  }

  override fun onDestroy() {
    tube?.dismiss()
    super.onDestroy()
  }

  override fun onWebViewCreate(webView: WebView) {
    page = webView
    // The system's text size would make the cards bigger than on other devices. The page gets it as
    // a number and uses it for menus and windows only (textSize).
    webView.settings.textZoom = 100
    webView.addJavascriptInterface(Page(this), "RecoloAndroid")
  }

  /** (Not possible until the window has the focus, so a few tries.) */
  fun keyboard(tries: Int = 8) {
    val web = page ?: return
    web.requestFocus()
    val shown = hasWindowFocus() && getSystemService(android.view.inputmethod.InputMethodManager::class.java).showSoftInput(web, 0)
    if (!shown && tries > 0) web.postDelayed({ keyboard(tries - 1) }, 250)
  }

  /** A tap on a reminder or a widget: the page shows its pin, or adds something. */
  private fun keepOpen(intent: Intent?) {
    Reminders.open = intent?.getStringExtra("open") ?: return
    page?.evaluateJavascript("window.dispatchEvent(new Event('recolo-open'))", null)
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    keepShared(intent)
    keepOpen(intent)
  }

  private fun keepShared(intent: Intent?) {
    if (intent == null) return
    val action = intent.action
    if (action != Intent.ACTION_SEND && action != Intent.ACTION_SEND_MULTIPLE) return
    val text = intent.getCharSequenceExtra(Intent.EXTRA_TEXT)?.toString() ?: ""
    val subject = intent.getStringExtra(Intent.EXTRA_SUBJECT) ?: ""
    val type = intent.type ?: ""
    val uris = mutableListOf<Uri>()
    if (action == Intent.ACTION_SEND) {
      @Suppress("DEPRECATION")
      intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM)?.let { uris.add(it) }
    } else {
      @Suppress("DEPRECATION")
      intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM)?.let { uris.addAll(it) }
    }
    // Taken: a later configuration change mustn't add it again.
    intent.action = Intent.ACTION_MAIN
    // Copying a big video takes a moment: not on the UI thread. The note appears when it's done.
    Thread {
      try {
        val inbox = File(filesDir, "share-inbox").apply { mkdirs() }
        val stamp = System.currentTimeMillis()
        val files = JSONArray()
        for ((i, uri) in uris.withIndex()) {
          val name = (displayName(uri) ?: "shared-${i + 1}").replace(Regex("[/\\\\]"), "_")
          val dir = File(inbox, "$stamp-$i").apply { mkdirs() }
          val out = File(dir, name)
          val input = contentResolver.openInputStream(uri) ?: continue
          input.use { src -> out.outputStream().use { src.copyTo(it) } }
          files.put(JSONObject().put("path", out.absolutePath).put("name", name).put("mime", contentResolver.getType(uri) ?: type))
        }
        if (files.length() == 0 && text.isBlank()) return@Thread
        val note = JSONObject().put("text", text).put("subject", subject).put("files", files)
        val tmp = File(inbox, "$stamp.tmp")
        tmp.writeText(note.toString())
        tmp.renameTo(File(inbox, "$stamp.json"))
      } catch (e: Exception) {
        Log.e("Recolo", "couldn't take the shared item", e)
      }
    }.start()
  }

  private fun displayName(uri: Uri): String? =
    try {
      contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
        if (c.moveToFirst()) c.getString(0) else null
      }
    } catch (e: Exception) {
      null
    } ?: uri.lastPathSegment
}

/** What the page can call as window.RecoloAndroid. */
class Page(private val activity: MainActivity) : Reminders.Page(activity) {
  /** The text size set in Android's settings (1.0: normal). */
  @JavascriptInterface fun textSize(): Float = activity.resources.configuration.fontScale

  /** The language to listen in and the words that can't wait, for when the page isn't there (VoiceActivity). */
  @JavascriptInterface fun voice(lang: String, now: String) {
    VoiceActivity.prefs(activity).edit().putString("lang", lang).putString("now", now).apply()
  }

  /** Which part of a board is on the screen: its widget shows the same. */
  @JavascriptInterface fun look(board: String, x: Float, y: Float, width: Float) {
    Widgets.prefs(activity).edit().putString("look.$board", "$x $y $width").apply()
  }

  /** Brings up the keyboard for the text field that has the focus (after a tap on a widget there was no tap in the page). */
  @JavascriptInterface fun keyboard() {
    activity.runOnUiThread { activity.keyboard() }
  }

  /** Opens the system's speech window (VoiceActivity); what was said waits in the share inbox. */
  @JavascriptInterface fun listen() {
    activity.runOnUiThread {
      activity.listened = true
      activity.startActivity(Intent(activity, VoiceActivity::class.java).putExtra("inside", true))
    }
  }

  /** Plays a YouTube video over the board. */
  @JavascriptInterface fun youtube(id: String, start: Int, title: String) {
    if (!Regex("[A-Za-z0-9_-]{11}").matches(id)) return
    activity.runOnUiThread {
      if (activity.tube == null && !activity.isFinishing) activity.tube = Tube(activity, id, maxOf(0, start), title).apply { show() }
    }
  }

  /** Opens a file kept in a board in another app, which may read just this file. Returns what went wrong. */
  @JavascriptInterface fun openFile(board: String, asset: String): String {
    val assets = File(activity.dataDir, "recolo/boards/$board/assets").canonicalFile
    val file = File(assets, asset).canonicalFile
    if (file.parentFile != assets || !assets.startsWith(File(activity.dataDir, "recolo/boards").canonicalFile)) return "No such file"
    if (!file.isFile) return "The file isn't on this device yet (it comes with the next sync)"
    val type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(file.extension.lowercase()) ?: "*/*"
    return try {
      val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", file)
      activity.startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(uri, type).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
      ""
    } catch (e: ActivityNotFoundException) {
      "No app on this device opens this kind of file"
    } catch (e: Exception) {
      Log.e("Recolo", "couldn't open the file", e)
      "Couldn't open the file: ${e.message}"
    }
  }
}
