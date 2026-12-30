package io.github.luminoowo.recolo

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.os.Bundle
import android.speech.RecognizerIntent
import android.util.Log
import android.widget.Toast
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

// Voice notes: shows the system's speech window (its app does the listening, so Recolo needs no
// microphone permission) and keeps what was said in the share inbox, marked `voice`. The page then
// asks where it goes. Started by the page, or by "Voice note" when the app's icon is held: then
// the board stays closed, and Recolo asks the next time it's opened.
class VoiceActivity : Activity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    if (savedInstanceState != null) return // turned while listening: the answer still comes
    val ask = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
      .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
      .putExtra(RecognizerIntent.EXTRA_PROMPT, "Voice note")
    try {
      @Suppress("DEPRECATION")
      startActivityForResult(ask, 1)
    } catch (e: ActivityNotFoundException) {
      say("No app on this device turns speech into text")
      finish()
    } catch (e: SecurityException) {
      say("The speech app can't be opened")
      finish()
    }
  }

  @Deprecated("Deprecated in Java")
  override fun onActivityResult(request: Int, result: Int, data: Intent?) {
    val text = data?.getStringArrayListExtra(RecognizerIntent.EXTRA_RESULTS)?.firstOrNull()?.trim() ?: ""
    if (result == RESULT_OK && text.isNotEmpty()) {
      try {
        val inbox = File(filesDir, "share-inbox").apply { mkdirs() }
        val note = JSONObject().put("text", text).put("subject", "").put("files", JSONArray()).put("voice", true)
        val tmp = File(inbox, "${System.currentTimeMillis()}-voice.tmp")
        tmp.writeText(note.toString())
        tmp.renameTo(File(inbox, tmp.nameWithoutExtension + ".json"))
        if (!intent.getBooleanExtra("inside", false)) say("Kept. Recolo asks where it goes when you open it.")
      } catch (e: Exception) {
        Log.e("Recolo", "couldn't keep the voice note", e)
        say("Couldn't keep the voice note")
      }
    } else if (result != RESULT_OK && result != RESULT_CANCELED) {
      say("The speech app didn't understand anything")
    }
    finish()
  }

  private fun say(text: String) = Toast.makeText(applicationContext, text, Toast.LENGTH_LONG).show()
}
