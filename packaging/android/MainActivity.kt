package io.github.luminoowo.recolo

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.OpenableColumns
import android.util.Log
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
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

  override fun onWebViewCreate(webView: WebView) {
    page = webView
    webView.addJavascriptInterface(Reminders.Page(this), "RecoloAndroid")
  }

  /** A tap on a reminder: the page shows its pin. */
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
