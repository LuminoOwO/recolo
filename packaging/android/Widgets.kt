package io.github.luminoowo.recolo

import android.app.Activity
import android.app.PendingIntent
import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ActivityNotFoundException
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Paint
import android.graphics.drawable.Icon
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.util.Log
import android.view.View
import android.widget.ArrayAdapter
import android.widget.ListView
import android.widget.RemoteViews
import android.widget.RemoteViewsService
import android.widget.Toast
import org.json.JSONArray
import org.json.JSONObject
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Locale
import java.util.concurrent.Executors
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt

// Homescreen widgets: a board's picture, one pin (its boxes can be ticked), quick add, next reminders.
// They work while Recolo isn't open: they read and change the boards through the app's own library
// (Boards, src-tauri/src/widgets.rs). They're drawn again when Recolo is left, when a box is ticked,
// and every half hour (WidgetJob, which also syncs, as long as there is a widget that shows a board).

/** The boards on this device, through the app's library. `dir`: the app's data folder. JSON, "" if it went wrong. */
object Boards {
  init {
    System.loadLibrary("recolo_lib")
  }

  @JvmStatic external fun list(dir: String): String
  @JvmStatic external fun scene(dir: String, board: String): String
  @JvmStatic external fun choices(dir: String, board: String): String
  @JvmStatic external fun pin(dir: String, board: String, id: String): String
  @JvmStatic external fun tick(dir: String, board: String, id: String, line: Int, said: String, on: Boolean): Boolean
  /** Says what went wrong, else "". */
  @JvmStatic external fun sync(dir: String): String

  fun one(json: String): JSONObject? = if (json.isEmpty()) null else JSONObject(json)
  fun many(json: String): List<JSONObject> = if (json.isEmpty()) listOf() else JSONArray(json).let { a -> (0 until a.length()).map { a.getJSONObject(it) } }
}

private val Context.boards: String get() = applicationInfo.dataDir
private const val MUTABLE = PendingIntent.FLAG_UPDATE_CURRENT or 0x02000000 // FLAG_MUTABLE (Android 12)
private const val FIXED = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE

object Widgets {
  /** Drawing takes a moment, and one after the other keeps the order. */
  private val work = Executors.newSingleThreadExecutor()

  fun prefs(c: Context) = c.getSharedPreferences("widgets", Context.MODE_PRIVATE)!!

  fun ids(c: Context, kind: Class<*>): IntArray = AppWidgetManager.getInstance(c)?.getAppWidgetIds(ComponentName(c, kind)) ?: intArrayOf()

  /** Runs in the background; `done` afterwards, whatever happens. */
  fun later(done: () -> Unit = {}, what: () -> Unit) = work.execute {
    try {
      what()
    } catch (e: Throwable) {
      Log.e("Recolo", "widget", e)
    } finally {
      done()
    }
  }

  /** Draws all widgets again. */
  fun refresh(c: Context) {
    val app = c.applicationContext
    if (KINDS.all { ids(app, it).isEmpty() }) return
    later { all(app) }
  }

  fun all(c: Context) {
    for (kind in KINDS) for (id in ids(c, kind)) draw(c, kind, id)
  }

  /** Reminders changed: only that list. */
  fun reminders(c: Context) {
    val app = c.applicationContext
    val all = ids(app, NextWidget::class.java)
    if (all.isNotEmpty()) later { all.forEach { draw(app, NextWidget::class.java, it) } }
  }

  @Suppress("DEPRECATION")
  private fun rows(c: Context, ids: IntArray) = AppWidgetManager.getInstance(c).notifyAppWidgetViewDataChanged(ids, R.id.widget_list)

  fun draw(c: Context, kind: Class<*>, id: Int) {
    val m = AppWidgetManager.getInstance(c)
    val v = try {
      when (kind) {
        BoardWidget::class.java -> board(c, m, id)
        PinWidget::class.java -> pin(c, m, id)
        AddWidget::class.java -> add(c)
        else -> next(c, id)
      }
    } catch (e: Throwable) {
      Log.e("Recolo", "widget", e)
      return
    }
    m.updateAppWidget(id, v)
    if (Build.VERSION.SDK_INT < 31 && (kind == PinWidget::class.java || kind == NextWidget::class.java)) rows(c, intArrayOf(id))
  }

  /** Opens Recolo: "board/pin", "board/", or "do:note/board" (note, link or alarm; see src/reminders.ts). */
  fun open(c: Context, what: String): PendingIntent =
    PendingIntent.getActivity(c, 0, Intent(c, MainActivity::class.java).setAction("open:$what").putExtra("open", what).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), FIXED)

  private fun choose(c: Context, id: Int): PendingIntent =
    PendingIntent.getActivity(c, id, Intent(c, WidgetSetup::class.java).setAction("choose:$id").putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), FIXED)

  /** What it showed is gone. */
  private fun gone(c: Context, id: Int, what: String) = RemoteViews(c.packageName, R.layout.widget_text).apply {
    setTextViewText(R.id.widget_title, what)
    setTextViewText(R.id.widget_text, "Tap to choose another one.")
    setInt(android.R.id.background, "setBackgroundResource", R.drawable.widget_paper_grey)
    setOnClickPendingIntent(android.R.id.background, choose(c, id))
  }

  /** The widget's size in pixels, made smaller when it's too big to hand over (twice: light and dark). */
  private fun size(c: Context, m: AppWidgetManager, id: Int): Triple<Int, Int, Float> {
    val o = m.getAppWidgetOptions(id)
    val d = c.resources.displayMetrics
    val upright = c.resources.configuration.orientation != Configuration.ORIENTATION_LANDSCAPE
    val w = (if (upright) o.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH) else o.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH)).let { if (it > 0) it else 250 } * d.density
    val h = (if (upright) o.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT) else o.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT)).let { if (it > 0) it else 180 } * d.density
    val k = min(1f, sqrt(d.widthPixels * d.heightPixels * 0.5f / (w * h)))
    return Triple(max(1, (w * k).toInt()), max(1, (h * k).toInt()), d.density * k)
  }

  /** The same picture for light and dark; the homescreen takes the one that fits (before Android 12: the one that fits now). */
  private fun picture(c: Context, v: RemoteViews, draw: (BoardPicture) -> android.graphics.Bitmap) {
    fun look(night: Boolean): android.graphics.Bitmap {
      val conf = Configuration(c.resources.configuration)
      conf.uiMode = conf.uiMode and Configuration.UI_MODE_NIGHT_MASK.inv() or (if (night) Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO)
      return draw(BoardPicture(c.createConfigurationContext(conf), night))
    }
    if (Build.VERSION.SDK_INT >= 31) v.setIcon(R.id.widget_picture, "setImageIcon", Icon.createWithBitmap(look(false)), Icon.createWithBitmap(look(true)))
    else v.setImageViewBitmap(R.id.widget_picture, look(c.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES))
  }

  private fun board(c: Context, m: AppWidgetManager, id: Int): RemoteViews {
    val board = prefs(c).getString("board.$id", null) ?: return gone(c, id, "No board chosen")
    val scene = Boards.one(Boards.scene(c.boards, board)) ?: return gone(c, id, "This board is gone")
    val look = prefs(c).getString("look.$board", null)?.split(" ")?.mapNotNull { it.toFloatOrNull() }?.takeIf { it.size == 3 && it[2] > 0 }?.let { Look(it[0], it[1], it[2]) }
    val (w, h, dp) = size(c, m, id)
    return RemoteViews(c.packageName, R.layout.widget_board).apply {
      picture(c, this) { it.draw(scene, look, w, h, dp) }
      setContentDescription(R.id.widget_picture, "Board: ${scene.getString("name")}")
      setOnClickPendingIntent(R.id.widget_picture, open(c, "$board/"))
      setOnClickPendingIntent(R.id.widget_plus, open(c, "do:note/$board"))
    }
  }

  private fun paper(color: String) = when (color) {
    "blue" -> R.drawable.widget_paper_blue
    "green" -> R.drawable.widget_paper_green
    "yellow" -> R.drawable.widget_paper_yellow
    "purple" -> R.drawable.widget_paper_purple
    "grey" -> R.drawable.widget_paper_grey
    else -> R.drawable.widget_paper_red // as on the board
  }

  private fun pin(c: Context, m: AppWidgetManager, id: Int): RemoteViews {
    val key = prefs(c).getString("pin.$id", null) ?: return gone(c, id, "No pin chosen")
    val (board, pin) = key.split("/")
    val p = Boards.one(Boards.pin(c.boards, board, pin)) ?: return gone(c, id, "This pin is gone")
    val show = open(c, key)
    val title = p.getString("title")
    if (p.getString("kind") == "image") {
      val (w, h, dp) = size(c, m, id)
      BoardPicture(c, false).photo(p.getString("picture"), "", w, h, dp)?.let { b ->
        return RemoteViews(c.packageName, R.layout.widget_photo).apply {
          setImageViewBitmap(R.id.widget_picture, b)
          setContentDescription(R.id.widget_picture, title.ifEmpty { "Picture" })
          setOnClickPendingIntent(R.id.widget_picture, show)
        }
      }
    }
    val lines = Lines.of(p)
    val v = if (lines.list) RemoteViews(c.packageName, R.layout.widget_list).apply {
      fill(c, this, "pin", id)
      setPendingIntentTemplate(R.id.widget_list, PendingIntent.getBroadcast(c, id, Intent(c, TickReceiver::class.java).setAction("tick:$key").putExtra("key", key), MUTABLE))
    } else RemoteViews(c.packageName, R.layout.widget_text).apply {
      setTextViewText(R.id.widget_text, if (p.getString("kind") == "link") listOf(p.getString("text"), p.getString("url")).filter { it.isNotBlank() }.joinToString("\n") else lines.rest.joinToString("\n"))
    }
    return v.apply {
      setTextViewText(R.id.widget_title, lines.title)
      setViewVisibility(R.id.widget_title, if (lines.title.isEmpty()) View.GONE else View.VISIBLE)
      setInt(android.R.id.background, "setBackgroundResource", paper(p.getString("color").ifEmpty { if (p.getString("kind") == "link") "blue" else "red" }))
      setOnClickPendingIntent(android.R.id.background, show)
      setOnClickPendingIntent(R.id.widget_title, show)
    }
  }

  /** The rows of a widget's list. From Android 12 on they're part of the widget; before, the homescreen
   * gets them from a service of ours (and then loses touch when Recolo's process ends). */
  private fun fill(c: Context, v: RemoteViews, kind: String, id: Int) {
    if (Build.VERSION.SDK_INT >= 31) {
      val items = RemoteViews.RemoteCollectionItems.Builder().setViewTypeCount(2)
      WidgetRows.of(c, kind, id.toString()).read().take(100).forEachIndexed { n, row -> items.addItem(n.toLong(), row) }
      v.setRemoteAdapter(R.id.widget_list, items.build())
    } else {
      @Suppress("DEPRECATION")
      v.setRemoteAdapter(R.id.widget_list, Intent(c, WidgetRows::class.java).setData(Uri.parse("recolo-widget:$kind/$id")))
    }
  }

  private fun add(c: Context) = RemoteViews(c.packageName, R.layout.widget_add).apply {
    setOnClickPendingIntent(R.id.widget_note, open(c, "do:note/"))
    setOnClickPendingIntent(R.id.widget_link, open(c, "do:link/"))
    setOnClickPendingIntent(R.id.widget_alarm, open(c, "do:alarm/"))
    setOnClickPendingIntent(R.id.widget_picture, PendingIntent.getActivity(c, 0, Intent(c, PictureActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), FIXED))
  }

  private fun next(c: Context, id: Int) = RemoteViews(c.packageName, R.layout.widget_next).apply {
    fill(c, this, "next", id)
    setEmptyView(R.id.widget_list, R.id.widget_none)
    setOnClickPendingIntent(R.id.widget_title, open(c, ""))
    setPendingIntentTemplate(R.id.widget_list, PendingIntent.getActivity(c, 1, Intent(c, MainActivity::class.java).setAction("open-next").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), MUTABLE))
  }

  val KINDS = listOf(BoardWidget::class.java, PinWidget::class.java, AddWidget::class.java, NextWidget::class.java)
}

/** A note's lines as its widget shows them: a heading, and the rest. */
class Lines(val title: String, val rest: List<String>, val first: Int, val list: Boolean) {
  companion object {
    private val BOX = Regex("^\\s*[-*] \\[([ xX])\\](.*)$")

    /** Ticked?, and the words next to the box; null: a line without a box. */
    fun box(line: String): Pair<Boolean, String>? = BOX.find(line)?.let { (it.groupValues[1] != " ") to it.groupValues[2].trim() }

    fun of(p: JSONObject): Lines {
      val lines = p.getString("text").split("\n")
      val list = lines.any { box(it) != null }
      val title = p.getString("title")
      // Something to tap that opens the note: a list's first line, if it's no box.
      return if (title.isNotEmpty() || !list) Lines(title, lines, 0, list)
      else if (box(lines[0]) == null && lines[0].isNotBlank()) Lines(lines[0].trim(), lines.drop(1), 1, true)
      else Lines("Checklist", lines, 0, true)
    }
  }
}

/** The rows of a checklist and of "Next up". */
class WidgetRows : RemoteViewsService() {
  override fun onGetViewFactory(i: Intent): RemoteViewsFactory {
    val (kind, id) = i.data!!.schemeSpecificPart.split("/")
    return of(applicationContext, kind, id)
  }

  companion object {
    fun of(c: Context, kind: String, id: String): Rows = if (kind == "pin") Checks(c, id) else Times(c)
  }

  abstract class Rows(val c: Context) : RemoteViewsFactory {
    var rows: List<RemoteViews> = listOf()
    abstract fun read(): List<RemoteViews>
    override fun onCreate() {}
    override fun onDestroy() {}
    override fun onDataSetChanged() {
      rows = try { read() } catch (e: Throwable) { Log.e("Recolo", "widget", e); listOf() }
    }
    override fun getCount() = rows.size
    override fun getViewAt(n: Int): RemoteViews? = rows.getOrNull(n)
    override fun getLoadingView(): RemoteViews? = null
    override fun getViewTypeCount() = 2
    override fun getItemId(n: Int) = n.toLong()
    override fun hasStableIds() = false
  }

  class Checks(c: Context, private val id: String) : Rows(c) {
    override fun read(): List<RemoteViews> {
      val (board, pin) = (Widgets.prefs(c).getString("pin.$id", null) ?: return listOf()).split("/")
      val lines = Lines.of(Boards.one(Boards.pin(c.boards, board, pin)) ?: return listOf())
      return lines.rest.mapIndexedNotNull { n, line ->
        val (on, said) = Lines.box(line) ?: return@mapIndexedNotNull if (line.isBlank()) null else RemoteViews(c.packageName, R.layout.widget_words).apply { setTextViewText(R.id.widget_said, line) }
        RemoteViews(c.packageName, R.layout.widget_line).apply {
          setTextViewText(R.id.widget_said, said)
          setInt(R.id.widget_said, "setPaintFlags", Paint.ANTI_ALIAS_FLAG or (if (on) Paint.STRIKE_THRU_TEXT_FLAG else 0))
          setTextColor(R.id.widget_said, if (on) 0x992d2a1e.toInt() else 0xff2d2a1e.toInt())
          setImageViewResource(R.id.widget_box, if (on) R.drawable.widget_box_on else R.drawable.widget_box_off)
          setContentDescription(R.id.widget_box, if (on) "Done" else "Not done")
          setOnClickFillInIntent(R.id.widget_row, Intent().putExtra("line", n + lines.first).putExtra("said", said).putExtra("on", !on))
        }
      }
    }
  }

  class Times(c: Context) : Rows(c) {
    override fun read() = Reminders.ahead(c).take(20).map { r ->
      val at = r.getString("at")
      val due = Reminders.millis(at) <= System.currentTimeMillis()
      RemoteViews(c.packageName, R.layout.widget_time).apply {
        setTextViewText(R.id.widget_said, r.optString("title").ifEmpty { "Reminder" })
        setTextViewText(R.id.widget_when, whenIs(at))
        val color = if (due) R.color.widget_due else R.color.widget_sub
        if (Build.VERSION.SDK_INT >= 31) setColor(R.id.widget_when, "setTextColor", color) else setTextColor(R.id.widget_when, c.getColor(color))
        setOnClickFillInIntent(R.id.widget_row, Intent().putExtra("open", r.getString("key")))
      }
    }

    /** "today 18:00", "tomorrow 9:00", "Mon 9:00", "12 Mar 9:00" (as in src/remind.ts). */
    private fun whenIs(at: String): String {
      val then = Calendar.getInstance().apply { timeInMillis = Reminders.millis(at) }
      val now = Calendar.getInstance()
      val time = "${then.get(Calendar.HOUR_OF_DAY)}:${"%02d".format(then.get(Calendar.MINUTE))}"
      for ((n, name) in listOf(0 to "today", 1 to "tomorrow", -1 to "yesterday")) {
        val day = (now.clone() as Calendar).apply { add(Calendar.DAY_OF_YEAR, n) }
        if (day.get(Calendar.YEAR) == then.get(Calendar.YEAR) && day.get(Calendar.DAY_OF_YEAR) == then.get(Calendar.DAY_OF_YEAR)) return "$name $time"
      }
      val week = (now.clone() as Calendar).apply { add(Calendar.DAY_OF_YEAR, 6) }
      val form = if (then.after(now) && then.before(week)) "EEE" else if (then.get(Calendar.YEAR) == now.get(Calendar.YEAR)) "d MMM" else "d MMM yyyy"
      return "${SimpleDateFormat(form, Locale.ENGLISH).format(then.time)} $time"
    }
  }
}

/** A box was tapped. */
class TickReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, i: Intent) {
    val c = context.applicationContext
    val (board, pin) = i.getStringExtra("key")?.split("/")?.takeIf { it.size == 2 } ?: return
    val wait = goAsync()
    Widgets.later({ wait.finish() }) {
      if (Boards.tick(c.boards, board, pin, i.getIntExtra("line", 0), i.getStringExtra("said") ?: "", i.getBooleanExtra("on", true))) WidgetJob.soon(c)
      Widgets.all(c)
    }
  }
}

/** Syncs and draws the widgets again: every half hour, and once a box was ticked (until that worked). */
class WidgetJob : JobService() {
  override fun onStartJob(p: JobParameters): Boolean {
    val c = applicationContext
    if (Widgets.KINDS.all { Widgets.ids(c, it).isEmpty() }) {
      getSystemService(JobScheduler::class.java).cancel(EVERY)
      return false
    }
    // (Not on the widgets' own thread: a slow server mustn't hold up a tick.)
    Thread {
      val fine = try {
        p.jobId == EVERY && Widgets.ids(c, BoardWidget::class.java).size + Widgets.ids(c, PinWidget::class.java).size == 0 || Boards.sync(c.boards).also { if (it.isNotEmpty()) Log.w("Recolo", "widget sync: $it") }.isEmpty()
      } catch (e: Throwable) {
        Log.e("Recolo", "widget sync", e)
        true
      }
      // Offline: a tick is tried again, after a while and then less and less often.
      Widgets.later({ jobFinished(p, !fine && p.jobId == SOON) }) { Widgets.all(c) }
    }.start()
    return true
  }

  override fun onStopJob(p: JobParameters) = p.jobId == SOON

  companion object {
    private const val EVERY = 7301
    private const val SOON = 7302

    fun every(c: Context) {
      val s = c.getSystemService(JobScheduler::class.java)
      if (s.getPendingJob(EVERY) == null) s.schedule(JobInfo.Builder(EVERY, ComponentName(c, WidgetJob::class.java)).setPeriodic(30 * 60_000L).setPersisted(true).build())
    }

    /** A few seconds after the last tick. (Without asking Android for a network: a server at home counts even without internet.) */
    fun soon(c: Context) {
      c.getSystemService(JobScheduler::class.java)
        .schedule(JobInfo.Builder(SOON, ComponentName(c, WidgetJob::class.java)).setMinimumLatency(2500).setOverrideDeadline(6000).setPersisted(true).build())
    }
  }
}

abstract class RecoloWidget : AppWidgetProvider() {
  override fun onUpdate(context: Context, m: AppWidgetManager, ids: IntArray) {
    val c = context.applicationContext
    WidgetJob.every(c)
    val wait = goAsync()
    Widgets.later({ wait?.finish() }) { ids.forEach { Widgets.draw(c, javaClass, it) } }
  }

  override fun onAppWidgetOptionsChanged(c: Context, m: AppWidgetManager, id: Int, options: Bundle) = onUpdate(c, m, intArrayOf(id))

  override fun onDeleted(c: Context, ids: IntArray) {
    Widgets.prefs(c).edit().apply { ids.forEach { remove("board.$it").remove("pin.$it") } }.apply()
  }
}

class BoardWidget : RecoloWidget()
class PinWidget : RecoloWidget()
class AddWidget : RecoloWidget()
class NextWidget : RecoloWidget()

/** Which board, and for "One pin" which of its pins. Comes up when such a widget is added or changed. */
class WidgetSetup : Activity() {
  private var id = AppWidgetManager.INVALID_APPWIDGET_ID
  private var forPin = false
  private var back: (() -> Unit)? = null

  override fun onCreate(b: Bundle?) {
    super.onCreate(b)
    id = intent.getIntExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id)
    // Left without choosing: the widget isn't added.
    setResult(RESULT_CANCELED, Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id))
    val kind = AppWidgetManager.getInstance(this).getAppWidgetInfo(id)?.provider
    if (kind?.packageName != packageName) return finish()
    forPin = kind.className == PinWidget::class.java.name
    pickBoard()
  }

  private fun choose(title: String, names: List<String>, none: String, picked: (Int) -> Unit) {
    this.title = title
    setContentView(ListView(this).apply {
      adapter = ArrayAdapter(this@WidgetSetup, android.R.layout.simple_list_item_1, names.ifEmpty { listOf(none) })
      setOnItemClickListener { _, _, n, _ -> if (n < names.size) picked(n) }
    })
  }

  private fun pickBoard() {
    back = null
    val all = Boards.many(Boards.list(boards))
    choose(if (forPin) "Which board is the pin on?" else "Which board?", all.map { it.getString("name") }, "No boards yet. Open Recolo first.") {
      val board = all[it].getString("id")
      if (forPin) pickPin(board, all[it].getString("name")) else done("board", board)
    }
  }

  private fun pickPin(board: String, name: String) {
    back = { pickBoard() }
    val all = Boards.many(Boards.choices(boards, board))
    val marks = mapOf("link" to "Link: ", "image" to "Picture: ")
    choose("Which pin on $name?", all.map { (if (it.getBoolean("checklist")) "\u2611 " else marks[it.getString("kind")] ?: "") + it.getString("label") }, "There are no notes, links or pictures on this board.") {
      done("pin", "$board/${all[it].getString("id")}")
    }
  }

  @Deprecated("Deprecated in Java")
  @Suppress("DEPRECATION")
  override fun onBackPressed() = back?.invoke() ?: super.onBackPressed()

  private fun done(what: String, value: String) {
    Widgets.prefs(this).edit().putString("$what.$id", value).commit()
    val c = applicationContext
    Widgets.later { Widgets.draw(c, if (forPin) PinWidget::class.java else BoardWidget::class.java, id) }
    WidgetJob.every(c)
    setResult(RESULT_OK, Intent().putExtra(AppWidgetManager.EXTRA_APPWIDGET_ID, id))
    finish()
  }
}

/** "Picture" in Quick add: chooses pictures and hands them to Recolo as if they were shared with it. */
class PictureActivity : Activity() {
  override fun onCreate(b: Bundle?) {
    super.onCreate(b)
    if (b != null) return
    try {
      @Suppress("DEPRECATION")
      startActivityForResult(Intent(Intent.ACTION_GET_CONTENT).setType("image/*").addCategory(Intent.CATEGORY_OPENABLE).putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true), 1)
    } catch (e: ActivityNotFoundException) {
      Toast.makeText(applicationContext, "No app on this device can choose pictures", Toast.LENGTH_LONG).show()
      finish()
    }
  }

  @Deprecated("Deprecated in Java")
  override fun onActivityResult(request: Int, result: Int, data: Intent?) {
    val all = ArrayList<Uri>()
    data?.clipData?.let { d -> for (n in 0 until d.itemCount) d.getItemAt(n).uri?.let { all.add(it) } }
    if (all.isEmpty()) data?.data?.let { all.add(it) }
    if (result == RESULT_OK && all.isNotEmpty()) {
      val clip = android.content.ClipData.newRawUri("", all[0]).apply { all.drop(1).forEach { addItem(android.content.ClipData.Item(it)) } }
      startActivity(Intent(this, MainActivity::class.java).setAction(Intent.ACTION_SEND_MULTIPLE).setType("image/*").putParcelableArrayListExtra(Intent.EXTRA_STREAM, all)
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION).apply { clipData = clip })
    }
    finish()
  }
}
