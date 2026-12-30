package io.github.luminoowo.recolo

import android.Manifest
import android.app.Activity
import android.app.AlarmManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.media.AudioAttributes
import android.media.RingtoneManager
import android.os.Build
import android.os.Bundle
import android.util.Log
import android.view.Gravity
import android.view.WindowManager
import android.webkit.JavascriptInterface
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Locale

// Reminders and alarms while Recolo isn't open. The page (src/remind.ts) hands over every pin that will
// remind, with its next time; Android wakes us then and we show a notification, or ring. What people
// answer there ("Done", "In 10 min") is kept until the page asks for it and writes it to the board.
//
// Times are wall-clock times ("2027-01-31T08:00"), as on the board: after a journey or a clock change
// they're worked out again.
object Reminders {
  private const val QUIET = "reminders"
  private const val LOUD = "alarms"
  const val FIRE = "io.github.luminoowo.recolo.FIRE"
  const val DONE = "io.github.luminoowo.recolo.DONE"
  const val SNOOZE = "io.github.luminoowo.recolo.SNOOZE"
  const val HUSH = "io.github.luminoowo.recolo.HUSH"
  const val SNOOZE_MIN = 10
  private const val RING_MIN = 10

  /** A pin to show once the page is there ("board/pin"), after a tap on its notification. */
  @Volatile var open: String? = null

  private fun file(c: Context, name: String) = File(c.filesDir, name)

  private fun read(c: Context, name: String): JSONArray =
    try { JSONArray(file(c, name).readText()) } catch (e: Exception) { JSONArray() }

  private fun write(c: Context, name: String, v: JSONArray) {
    val tmp = file(c, "$name.tmp")
    tmp.writeText(v.toString())
    tmp.renameTo(file(c, name))
  }

  private fun JSONArray.items() = (0 until length()).map { getJSONObject(it) }

  private fun format() = SimpleDateFormat("yyyy-MM-dd'T'HH:mm", Locale.US)
  fun millis(wall: String): Long = try { format().parse(wall)?.time ?: 0 } catch (e: Exception) { 0 }
  fun wall(ms: Long): String = format().format(ms)

  /** The first time after `after` that a repeating reminder comes up; null: it doesn't repeat. */
  fun next(start: String, repeat: String, after: Long): String? {
    val (field, step) = when (repeat) {
      "daily", "weekdays" -> Calendar.DAY_OF_MONTH to 1
      "weekly" -> Calendar.DAY_OF_MONTH to 7
      "monthly" -> Calendar.MONTH to 1
      "yearly" -> Calendar.YEAR to 1
      else -> return null
    }
    // Counted from the start each time, so the 31st stays the 31st after a short month.
    for (n in 0..40000) {
      val c = Calendar.getInstance()
      c.timeInMillis = millis(start)
      c.add(field, n * step)
      val day = c.get(Calendar.DAY_OF_WEEK)
      if (repeat == "weekdays" && (day == Calendar.SATURDAY || day == Calendar.SUNDAY)) continue
      if (c.timeInMillis > after) return wall(c.timeInMillis)
    }
    return null
  }

  private fun fireIntent(c: Context, key: String) =
    PendingIntent.getBroadcast(c, key.hashCode(), Intent(c, ReminderReceiver::class.java).setAction(FIRE).putExtra("key", key), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)

  /** The page's list replaces ours. Items: key ("board/pin"), title, text, at (the time that's due or
   * comes next), start, repeat, loud. */
  @Synchronized fun set(c: Context, list: JSONArray) {
    val keys = list.items().map { it.getString("key") }.toSet()
    val alarms = c.getSystemService(AlarmManager::class.java)
    for (old in read(c, "reminders.json").items()) {
      val key = old.getString("key")
      if (key !in keys) {
        alarms.cancel(fireIntent(c, key))
        clear(c, key)
      }
    }
    write(c, "reminders.json", list)
    // What was shown for pins that don't remind any more is forgotten.
    write(c, "reminders-shown.json", JSONArray(read(c, "reminders-shown.json").items().filter { it.getString("key") in keys }))
    list.items().forEach { plan(c, it) }
    Widgets.reminders(c)
  }

  /** What's due or comes next, soonest first (the "Next up" widget). What was answered already is left out. */
  @Synchronized fun ahead(c: Context): List<JSONObject> {
    val done = read(c, "reminders-answers.json").items().filter { !it.has("snooze") }.map { it.getString("key") to it.getString("at") }
    return read(c, "reminders.json").items().filter { (it.getString("key") to it.getString("at")) !in done }.sortedBy { it.getString("at") }
  }

  /** Works everything out again: after a restart, an update, a new time or time zone. */
  @Synchronized fun planAll(c: Context) = read(c, "reminders.json").items().forEach { plan(c, it) }

  private fun shown(c: Context, item: JSONObject) =
    read(c, "reminders-shown.json").items().any { it.getString("key") == item.getString("key") && it.getString("at") == item.getString("at") }

  private fun plan(c: Context, item: JSONObject) {
    val at = millis(item.getString("at"))
    if (at <= System.currentTimeMillis()) return fire(c, item.getString("key"))
    val alarms = c.getSystemService(AlarmManager::class.java)
    val go = fireIntent(c, item.getString("key"))
    val exact = Build.VERSION.SDK_INT < 31 || alarms.canScheduleExactAlarms()
    when {
      !exact -> alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, go)
      // Shown in the status bar and never put off by battery saving.
      item.optBoolean("loud") -> alarms.setAlarmClock(AlarmManager.AlarmClockInfo(at, openIntent(c, item.getString("key"))), go)
      else -> alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, go)
    }
  }

  private fun openIntent(c: Context, key: String) =
    PendingIntent.getActivity(c, key.hashCode(), Intent(c, MainActivity::class.java).setAction("open:$key").putExtra("open", key), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)

  private fun channels(c: Context) {
    if (Build.VERSION.SDK_INT < 26) return
    val m = c.getSystemService(NotificationManager::class.java)
    m.createNotificationChannel(NotificationChannel(QUIET, "Reminders", NotificationManager.IMPORTANCE_HIGH))
    m.createNotificationChannel(NotificationChannel(LOUD, "Alarms", NotificationManager.IMPORTANCE_HIGH).apply {
      description = "Rings until you react"
      enableVibration(true)
      vibrationPattern = longArrayOf(0, 700, 500, 700, 500)
      lockscreenVisibility = NotificationCompat.VISIBILITY_PUBLIC
      setSound(RingtoneManager.getDefaultUri(RingtoneManager.TYPE_ALARM), AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ALARM).setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build())
    })
  }

  /** It's time: the notification, and the next time of a repeating one. */
  @Synchronized fun fire(c: Context, key: String) {
    val list = read(c, "reminders.json")
    val item = list.items().find { it.getString("key") == key } ?: return
    val at = item.getString("at")
    if (millis(at) > System.currentTimeMillis() + 30_000) return plan(c, item) // the clock was set back
    if (!shown(c, item)) {
      write(c, "reminders-shown.json", JSONArray(read(c, "reminders-shown.json").items().filter { it.getString("key") != key } + JSONObject().put("key", key).put("at", at)))
      show(c, item)
    }
    next(item.getString("start"), item.optString("repeat"), maxOf(millis(at), System.currentTimeMillis()))?.let {
      item.put("at", it)
      write(c, "reminders.json", list)
      plan(c, item)
    }
    Widgets.reminders(c)
  }

  private fun answer(c: Context, what: String, key: String, at: String) =
    PendingIntent.getBroadcast(c, key.hashCode(), Intent(c, ReminderReceiver::class.java).setAction(what).putExtra("key", key).putExtra("at", at), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)

  /** Nobody reacted to a ringing alarm for a while: it stays as a silent notification. */
  @Synchronized fun hush(c: Context, item: JSONObject) {
    val id = item.getString("key").hashCode()
    val there = c.getSystemService(NotificationManager::class.java).activeNotifications.any { it.id == id && it.tag == null }
    if (!there) return
    NotificationManagerCompat.from(c).cancel(id)
    show(c, item.put("loud", false), silent = true)
  }

  private fun hushIntent(c: Context, key: String, item: JSONObject?) =
    PendingIntent.getBroadcast(c, key.hashCode(), Intent(c, ReminderReceiver::class.java).setAction(HUSH).putExtra("key", key).putExtra("item", item?.toString()), PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)

  private fun hushLater(c: Context, go: PendingIntent) {
    val alarms = c.getSystemService(AlarmManager::class.java)
    val at = System.currentTimeMillis() + RING_MIN * 60_000L
    if (Build.VERSION.SDK_INT < 31 || alarms.canScheduleExactAlarms()) alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, go)
    else alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, go)
  }

  /** It was answered: the notification and the ringing screen go. */
  fun clear(c: Context, key: String) {
    NotificationManagerCompat.from(c).cancel(key.hashCode())
    c.getSystemService(AlarmManager::class.java).cancel(hushIntent(c, key, null))
    AlarmActivity.close(key)
  }

  private fun show(c: Context, item: JSONObject, silent: Boolean = false) {
    channels(c)
    val key = item.getString("key")
    val at = item.getString("at")
    val loud = item.optBoolean("loud")
    val n = NotificationCompat.Builder(c, if (loud) LOUD else QUIET)
      .setSmallIcon(R.drawable.ic_reminder)
      .setColor(Color.rgb(0x3f, 0x97, 0xe0))
      .setContentTitle(item.optString("title").ifEmpty { "Reminder" })
      .setContentText(item.optString("text"))
      .setStyle(NotificationCompat.BigTextStyle().bigText(item.optString("text")))
      .setWhen(millis(at)).setShowWhen(true)
      .setPriority(NotificationCompat.PRIORITY_HIGH)
      .setCategory(if (loud) NotificationCompat.CATEGORY_ALARM else NotificationCompat.CATEGORY_REMINDER)
      .setContentIntent(openIntent(c, key))
      .setAutoCancel(!loud)
      .setOngoing(loud)
      .setSilent(silent)
      .addAction(0, if (loud) "Stop" else "Done", answer(c, DONE, key, at))
      .addAction(0, "In $SNOOZE_MIN min", answer(c, SNOOZE, key, at))
    if (Build.VERSION.SDK_INT < 26) n.setDefaults(NotificationCompat.DEFAULT_ALL)
    if (loud) {
      n.setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
      val ring = Intent(c, AlarmActivity::class.java).setAction("ring:$key").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        .putExtra("key", key).putExtra("at", at).putExtra("title", item.optString("title")).putExtra("text", item.optString("text"))
      n.setFullScreenIntent(PendingIntent.getActivity(c, key.hashCode(), ring, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE), true)
    }
    val built = n.build()
    if (loud) built.flags = built.flags or android.app.Notification.FLAG_INSISTENT // rings until answered
    try {
      NotificationManagerCompat.from(c).notify(key.hashCode(), built)
      if (loud) hushLater(c, hushIntent(c, key, item))
    } catch (e: SecurityException) {
      Log.w("Recolo", "notifications aren't allowed")
    }
  }

  /** "Done" or "In 10 min" outside the page. */
  @Synchronized fun answered(c: Context, what: String, key: String, at: String) {
    clear(c, key)
    val ack = JSONObject().put("key", key).put("at", at)
    if (what == SNOOZE) {
      // To the minute, rounded up: never less than ten.
      val until = wall(System.currentTimeMillis() + SNOOZE_MIN * 60_000L + 59_999L)
      ack.put("snooze", until)
      val list = read(c, "reminders.json")
      list.items().find { it.getString("key") == key }?.let {
        it.put("at", until)
        write(c, "reminders.json", list)
        plan(c, it)
      }
    }
    write(c, "reminders-answers.json", read(c, "reminders-answers.json").put(ack))
    Widgets.reminders(c)
  }

  @Synchronized fun takeAnswers(c: Context): String {
    val a = read(c, "reminders-answers.json")
    if (a.length() > 0) file(c, "reminders-answers.json").delete()
    return a.toString()
  }

  /** What the page can call (window.RecoloAndroid). */
  open class Page(private val activity: MainActivity) {
    @JavascriptInterface fun setReminders(json: String) = try { set(activity, JSONArray(json)) } catch (e: Exception) { Log.e("Recolo", "reminders", e); Unit }

    @JavascriptInterface fun takeAnswers(): String = takeAnswers(activity)

    /** Answered in the page: the notification goes (and stops ringing). */
    @JavascriptInterface fun clear(key: String) = clear(activity, key)

    @JavascriptInterface fun takeOpen(): String = (open ?: "").also { open = null }

    @JavascriptInterface fun allowed(): Boolean = NotificationManagerCompat.from(activity).areNotificationsEnabled()

    /** Asks once whether notifications are fine (Android 13 and newer). */
    @JavascriptInterface fun ask() {
      if (Build.VERSION.SDK_INT >= 33 && activity.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
        activity.runOnUiThread { activity.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 71) }
      }
    }
  }
}

class ReminderReceiver : BroadcastReceiver() {
  override fun onReceive(c: Context, i: Intent) {
    val key = i.getStringExtra("key")
    when (i.action) {
      Reminders.FIRE -> key?.let { Reminders.fire(c, it) }
      Reminders.DONE, Reminders.SNOOZE -> key?.let { Reminders.answered(c, i.action!!, it, i.getStringExtra("at") ?: "") }
      Reminders.HUSH -> i.getStringExtra("item")?.let { Reminders.hush(c, JSONObject(it)) }
      else -> Reminders.planAll(c) // started, updated, other clock
    }
  }
}

/** The ringing alarm over the lock screen. It shows only the alarm itself, never the board behind it. */
class AlarmActivity : Activity() {
  companion object {
    private var open: AlarmActivity? = null

    fun close(key: String) {
      val a = open ?: return
      a.runOnUiThread { if (a.intent.getStringExtra("key") == key) a.finish() }
    }
  }

  override fun onDestroy() {
    if (open === this) open = null
    super.onDestroy()
  }

  override fun onCreate(b: Bundle?) {
    super.onCreate(b)
    if (Build.VERSION.SDK_INT >= 27) {
      setShowWhenLocked(true)
      setTurnScreenOn(true)
    } else {
      @Suppress("DEPRECATION")
      window.addFlags(WindowManager.LayoutParams.FLAG_SHOW_WHEN_LOCKED or WindowManager.LayoutParams.FLAG_TURN_SCREEN_ON)
    }
    window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    open = this
    draw()
  }

  override fun onNewIntent(i: Intent) {
    super.onNewIntent(i)
    intent = i
    draw()
  }

  private fun draw() {
    val key = intent.getStringExtra("key") ?: return finish()
    val at = intent.getStringExtra("at") ?: ""
    val dp = resources.displayMetrics.density
    fun text(s: String, size: Float, color: Int) = TextView(this).apply {
      text = s
      textSize = size
      gravity = Gravity.CENTER
      setTextColor(color)
      setPadding(0, 0, 0, (12 * dp).toInt())
    }
    fun button(s: String, what: String) = Button(this).apply {
      text = s
      textSize = 20f
      isAllCaps = false
      layoutParams = LinearLayout.LayoutParams((260 * dp).toInt(), (72 * dp).toInt()).apply { topMargin = (14 * dp).toInt() }
      setOnClickListener {
        Reminders.answered(this@AlarmActivity, what, key, at)
        finish()
      }
    }
    setContentView(LinearLayout(this).apply {
      orientation = LinearLayout.VERTICAL
      gravity = Gravity.CENTER
      setBackgroundColor(Color.rgb(0x1b, 0x2c, 0x40))
      setPadding((24 * dp).toInt(), 0, (24 * dp).toInt(), 0)
      addView(text(at.substringAfter('T'), 72f, Color.WHITE))
      addView(text(intent.getStringExtra("title").orEmpty(), 26f, Color.WHITE))
      intent.getStringExtra("text")?.takeIf { it.isNotBlank() }?.let { addView(text(it, 16f, Color.LTGRAY).apply { maxLines = 6 }) }
      addView(button("Stop", Reminders.DONE))
      addView(button("In ${Reminders.SNOOZE_MIN} min", Reminders.SNOOZE))
    })
  }
}
