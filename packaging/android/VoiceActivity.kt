package io.github.luminoowo.recolo

import android.app.Activity
import android.app.PendingIntent
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.service.quicksettings.TileService
import android.speech.RecognizerIntent
import android.util.Log
import android.widget.Toast
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

// Voice notes: shows the system's speech window (its app does the listening, so Recolo needs no
// microphone permission) and keeps what was said in the share inbox, marked `voice`. The page then
// works out what was meant and asks where it goes. Started
//  - by the page,
//  - by "Voice note" when the app's icon is held, or its quick settings tile: the board stays closed
//    and Recolo asks the next time it's opened, unless it's something that can't wait (a reminder),
//  - as the phone's assistant (.Assistant, ACTION_ASSIST): opens Recolo afterwards,
//  - by another assistant's "take a note" (.Assistant, CREATE_NOTE), which brings the text along.
class VoiceActivity : Activity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)
    if (savedInstanceState != null) return // turned while listening: the answer still comes
    if (intent.action == CREATE_NOTE) {
      val text = listOf(Intent.EXTRA_SUBJECT, NOTE_NAME, Intent.EXTRA_TEXT, NOTE_TEXT)
        .mapNotNull { intent.getCharSequenceExtra(it)?.toString()?.trim() }.filter { it.isNotEmpty() }.distinct().joinToString("\n")
      if (text.isNotEmpty()) {
        keep(text.take(20_000))
        return finish()
      }
    }
    val ask = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
      .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
      .putExtra(RecognizerIntent.EXTRA_PROMPT, "Voice note")
    prefs(this).getString("lang", "").let { if (!it.isNullOrEmpty()) ask.putExtra(RecognizerIntent.EXTRA_LANGUAGE, it) }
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
    if (result == RESULT_OK && text.isNotEmpty()) keep(text)
    else if (result != RESULT_OK && result != RESULT_CANCELED) say("The speech app didn't understand anything")
    finish()
  }

  private fun keep(text: String) {
    try {
      val inbox = File(filesDir, "share-inbox").apply { mkdirs() }
      val now = System.currentTimeMillis()
      val note = JSONObject().put("text", text).put("subject", "").put("files", JSONArray()).put("voice", true).put("at", now)
      val tmp = File(inbox, "$now-voice.tmp")
      tmp.writeText(note.toString())
      tmp.renameTo(File(inbox, "$now-voice.json"))
    } catch (e: Exception) {
      Log.e("Recolo", "couldn't keep the voice note", e)
      return say("Couldn't keep the voice note")
    }
    if (intent.getBooleanExtra("inside", false)) return
    if (intent.action == Intent.ACTION_ASSIST || cantWait(text)) {
      startActivity(Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    } else say("Kept. Recolo asks where it goes when you open it.")
  }

  /** Reminders, alarms, "open …" and searches need Recolo now; which words those are, the page tells (Page.voice). */
  private fun cantWait(text: String): Boolean {
    val words = try {
      JSONArray(prefs(this).getString("now", null) ?: """["remind me","reminder","wake me","set an alarm","alarm","open","search","find"]""")
    } catch (e: Exception) {
      return false
    }
    val said = text.lowercase()
    return (0 until words.length()).map { words.optString(it) }.any { it.isNotEmpty() && said.startsWith(it) && !(said.getOrNull(it.length)?.isLetterOrDigit() ?: false) }
  }

  private fun say(text: String) = Toast.makeText(applicationContext, text, Toast.LENGTH_LONG).show()

  companion object {
    const val CREATE_NOTE = "com.google.android.gms.actions.CREATE_NOTE"
    const val NOTE_NAME = "com.google.android.gms.actions.extra.NAME"
    const val NOTE_TEXT = "com.google.android.gms.actions.extra.TEXT"
    fun prefs(c: Context) = c.getSharedPreferences("voice", Context.MODE_PRIVATE)!!
  }
}

/** The quick settings tile "Voice note". */
class VoiceTile : TileService() {
  override fun onClick() {
    val open = Intent(this, VoiceActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    if (Build.VERSION.SDK_INT >= 34) startActivityAndCollapse(PendingIntent.getActivity(this, 0, open, PendingIntent.FLAG_IMMUTABLE))
    else @Suppress("DEPRECATION", "StartActivityAndCollapseDeprecated") startActivityAndCollapse(open)
  }
}
