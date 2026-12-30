package io.github.luminoowo.recolo

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.RadialGradient
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Shader
import android.graphics.Typeface
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import android.text.TextUtils
import org.json.JSONObject
import java.io.File
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min

/** The part of a board someone last looked at: its middle and how much of it fitted across the screen. */
class Look(val x: Float, val y: Float, val width: Float)

// Draws a board for its homescreen widget, from the board itself (crates/recolo-core/src/widget.rs):
// the app needn't be open. Everything is in board units, like the page (src/style.css has the colours).
class BoardPicture(private val c: Context, private val night: Boolean) {
  private class Card(val o: JSONObject) {
    val kind: String = o.getString("kind")
    val title: String = o.getString("title")
    val text: String = o.getString("text")
    val picture: String = o.getString("picture")
    /** An alarm's time. */
    val clock: String = o.getString("clock")
    val open = kind == "folder" && !o.getBoolean("folded")
    val color: String = o.getString("color").ifEmpty { mapOf("note" to "red", "link" to "blue", "image" to "green", "file" to "yellow", "dir" to "yellow")[kind] ?: "blue" }
    val x = o.getDouble("x").toFloat()
    val y = o.getDouble("y").toFloat()
    val w = max(20f, o.getDouble("w").toFloat())
    var h = o.getDouble("h").toFloat()
    val box get() = RectF(x, y, x + w, y + h)
    val pinX get() = x + w / 2
    val pinY get() = y + 7
    var heading: StaticLayout? = null
    var body: StaticLayout? = null
  }

  private val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
  private val ink = if (night) 0xffdbe8f5.toInt() else 0xff1e395b.toInt()
  private val faint = if (night) 0xff9fb0c2.toInt() else 0xff586b80.toInt()
  private val edge = if (night) 0xff4a5a6c.toInt() else 0xff9fb4c9.toInt()

  /** A bitmap of w × h pixels with round corners and the board's name along the bottom. */
  fun draw(scene: JSONObject, look: Look?, w: Int, h: Int, dp: Float): Bitmap {
    val out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
    val g = Canvas(out)
    val cards = scene.getJSONArray("cards").let { a -> (0 until a.length()).map { Card(a.getJSONObject(it)) } }
    cards.forEach { measure(it) }

    // Where they last looked, unless nothing is there (any more); else all of it, but not tiny.
    fun around(x: Float, y: Float, width: Float) = (width / w * h).let { RectF(x - width / 2, y - it / 2, x + width / 2, y + it / 2) }
    var view = look?.let { around(it.x, it.y, it.width) }
    if (view == null || cards.none { RectF.intersects(it.box, view!!) }) {
      val all = RectF()
      cards.forEachIndexed { i, card -> if (i == 0) all.set(card.box) else all.union(card.box) }
      all.inset(-40f, -40f)
      view = around(all.centerX(), all.centerY(), max(max(all.width(), all.height() / h * w), 300f).coerceAtMost(1600f))
    }

    g.save()
    g.scale(w / view.width(), w / view.width())
    g.translate(-view.left, -view.top)
    // One tile covers 512 board units.
    val cork = BitmapFactory.decodeResource(c.resources, R.drawable.widget_cork, BitmapFactory.Options().apply { inScaled = false })
    paint.shader = BitmapShader(cork, Shader.TileMode.REPEAT, Shader.TileMode.REPEAT)
    g.drawRect(view, paint)
    paint.shader = null
    val seen = RectF(view).apply { inset(-30f, -30f) }
    for (card in cards) if (RectF.intersects(card.box, seen)) card(g, card, w / view.width())
    val lines = scene.getJSONArray("lines")
    for (i in 0 until lines.length()) lines.getJSONArray(i).let { string(g, cards[it.getInt(0)], cards[it.getInt(1)]) }
    for (card in cards) if (!card.open && RectF.intersects(card.box, seen)) pushpin(g, card)
    g.restore()

    // The name, on a dark strip. (The "+" on it is a button of the widget.)
    val strip = 40 * dp
    paint.color = 0xb80f1c2a.toInt()
    g.drawRect(0f, h - strip, w.toFloat(), h.toFloat(), paint)
    val name = type(16 * dp, Color.WHITE)
    g.drawText(TextUtils.ellipsize(scene.getString("name"), name, w - 64 * dp, TextUtils.TruncateAt.END).toString(), 14 * dp, h - strip / 2 + 5.5f * dp, name)
    round(g, w, h, 16 * dp)
    return out
  }

  /** A picture pin on its own: it fills the widget. */
  fun photo(file: String, title: String, w: Int, h: Int, dp: Float): Bitmap? {
    val pic = decode(file, max(w, h)) ?: return null
    val out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
    val g = Canvas(out)
    cover(g, pic, RectF(0f, 0f, w.toFloat(), h.toFloat()))
    if (title.isNotEmpty()) {
      paint.color = 0xb80f1c2a.toInt()
      g.drawRect(0f, h - 32 * dp, w.toFloat(), h.toFloat(), paint)
      val t = type(14 * dp, Color.WHITE)
      g.drawText(TextUtils.ellipsize(title, t, w - 28 * dp, TextUtils.TruncateAt.END).toString(), 14 * dp, h - 11 * dp, t)
    }
    round(g, w, h, 16 * dp)
    return out
  }

  private fun type(size: Float, color: Int, bold: Boolean = false) = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
    textSize = size
    this.color = color
    if (bold) typeface = Typeface.DEFAULT_BOLD
  }

  private fun words(s: String, p: TextPaint, width: Float, lines: Int): StaticLayout =
    StaticLayout.Builder.obtain(s, 0, s.length, p, max(10, width.toInt())).setMaxLines(lines).setEllipsize(TextUtils.TruncateAt.END)
      .setLineSpacing(0f, 1.15f).setAlignment(Layout.Alignment.ALIGN_NORMAL).build()

  private fun measure(k: Card) {
    if (k.clock.isNotEmpty()) k.h = 110f
    else when (k.kind) {
      "note" -> {
        val dark = 0xff2d2a1e.toInt()
        if (k.title.isNotEmpty()) k.heading = words(k.title, type(13f, dark, true), k.w - 28, 4)
        val said = k.text.lines().joinToString("\n") { it.replace(Regex("^\\s*[-*] \\[ \\]\\s?"), "\u2610 ").replace(Regex("^\\s*[-*] \\[[xX]\\]\\s?"), "\u2611 ") }
        if (said.isNotEmpty()) k.body = words(said, type(12.5f, dark), k.w - 28, 60)
        k.h = max(90f, 34f + (k.heading?.let { it.height + 4 } ?: 0) + (k.body?.height ?: 0))
      }
      "image" -> k.h = (size(k.picture)?.let { (iw, ih) -> ((k.w - 20) * ih / iw).coerceIn(60f, 520f) } ?: 150f) + 36
      "link" -> {
        k.heading = words(k.title, type(13f, ink, true), k.w - 20, 3)
        val shot = if (k.picture.isEmpty()) 0f else shot(k)
        k.h = shot + 34f + 14 + k.heading!!.height + (if (shot > 0) 0 else 18)
      }
    }
  }

  private fun shot(k: Card) = k.w * 0.52f

  private fun card(g: Canvas, k: Card, scale: Float) {
    val b = k.box
    // The shadow: soft enough without a blur (drawn small).
    paint.color = 0x22000000
    for (i in 1..3) g.drawRoundRect(RectF(b.left - i + 1, b.top + i, b.right + i - 1, b.bottom + 2.2f * i), 5f, 5f, paint)
    when {
      k.clock.isNotEmpty() -> {
        frame(g, b)
        line(g, k.clock, type(40f, ink).apply { typeface = Typeface.create("sans-serif-light", Typeface.NORMAL) }, b.left + 14, b.top + 60, b.width() - 28)
        line(g, k.title.ifEmpty { "Alarm" }, type(13f, ink, true), b.left + 14, b.top + 84, b.width() - 28)
      }
      k.kind == "note" -> {
        val (top, bottom) = PAPER[k.color] ?: PAPER["red"]!!
        fill(g, b, 2f, top, bottom)
        text(g, k.heading, b.left + 14, b.top + 20)
        text(g, k.body, b.left + 14, b.top + 20 + (k.heading?.let { it.height + 4 } ?: 0))
      }
      k.kind == "image" -> {
        paint.color = if (night) 0xffe9e6df.toInt() else 0xfffbfaf6.toInt()
        g.drawRect(b, paint)
        val hole = RectF(b.left + 10, b.top + 10, b.right - 10, b.bottom - 26)
        val pic = decode(k.picture, (max(hole.width(), hole.height()) * scale).toInt())
        if (pic != null) cover(g, pic, hole) else {
          paint.color = 0xffdddddd.toInt()
          g.drawRect(hole, paint)
        }
        if (k.o.getString("title").isNotEmpty()) line(g, k.title, type(11.5f, 0xff3a3a3a.toInt()), hole.left, b.bottom - 9, hole.width())
      }
      k.open -> {
        fill(g, b, 6f, if (night) 0xff34475c.toInt() else 0xffb7d0ea.toInt(), if (night) 0xff24313f.toInt() else 0xff93b4d6.toInt())
        paint.color = if (night) 0x66000000 else 0x66fff6e4
        g.drawRect(b.left + 6, b.top + 34, b.right - 6, b.bottom - 6, paint)
        icon(g, R.drawable.widget_folder, RectF(b.left + 9, b.top + 9, b.left + 25, b.top + 25))
        line(g, k.title, type(12f, if (night) Color.WHITE else Color.BLACK), b.left + 31, b.top + 21, b.width() - 40)
      }
      k.kind == "folder" -> {
        frame(g, b)
        icon(g, R.drawable.widget_folder, RectF(b.centerX() - 24, b.top + 24, b.centerX() + 24, b.top + 64))
        val t = type(13f, ink, true).apply { textAlign = Paint.Align.CENTER }
        line(g, k.title, t, b.centerX(), b.top + 84, b.width() - 20)
      }
      k.kind == "link" -> {
        frame(g, b)
        var y = b.top
        if (k.picture.isNotEmpty()) decode(k.picture, (k.w * scale).toInt())?.let { cover(g, it, RectF(b.left + 1, b.top + 1, b.right - 1, b.top + shot(k))) }
        if (k.picture.isNotEmpty()) y += shot(k)
        fill(g, RectF(b.left + 1, y + 1, b.right - 1, y + 32), 3f, if (night) 0xff3b4655.toInt() else 0xfffbfdff.toInt(), if (night) 0xff2a333e.toInt() else 0xffdce8f5.toInt())
        icon(g, R.drawable.widget_link, RectF(b.left + 10, y + 11, b.left + 26, y + 27))
        val url = k.o.getString("url")
        line(g, android.net.Uri.parse(url).host?.removePrefix("www.") ?: "", type(11f, faint), b.left + 32, y + 23, b.width() - 42)
        text(g, k.heading, b.left + 10, y + 39)
        if (k.picture.isEmpty()) line(g, url, type(11.5f, if (night) 0xff7cc0ff.toInt() else 0xff1a5fb4.toInt()), b.left + 10, b.bottom - 9, b.width() - 20)
      }
      else -> {
        frame(g, b)
        line(g, k.title, type(13f, ink, true), b.left + 12, b.centerY() + 6, b.width() - 24)
      }
    }
  }

  private fun fill(g: Canvas, b: RectF, r: Float, top: Int, bottom: Int) {
    paint.color = Color.BLACK // (its alpha counts for the gradient too)
    paint.shader = LinearGradient(0f, b.top, 0f, b.bottom, top, bottom, Shader.TileMode.CLAMP)
    g.drawRoundRect(b, r, r, paint)
    paint.shader = null
  }

  private fun frame(g: Canvas, b: RectF) {
    paint.color = edge
    g.drawRoundRect(b, 4f, 4f, paint)
    fill(g, RectF(b.left + 1, b.top + 1, b.right - 1, b.bottom - 1), 3f, if (night) 0xff2f3843.toInt() else Color.WHITE, if (night) 0xff262d36.toInt() else 0xfff6f9fc.toInt())
  }

  private fun text(g: Canvas, l: StaticLayout?, x: Float, y: Float) {
    if (l == null) return
    g.save()
    g.translate(x, y)
    l.draw(g)
    g.restore()
  }

  private fun line(g: Canvas, s: String, t: TextPaint, x: Float, y: Float, width: Float) =
    g.drawText(TextUtils.ellipsize(s.replace('\n', ' '), t, max(0f, width), TextUtils.TruncateAt.END).toString(), x, y, t)

  private fun icon(g: Canvas, id: Int, to: RectF) {
    val b = icons.getOrPut(id) { BitmapFactory.decodeResource(c.resources, id, BitmapFactory.Options().apply { inScaled = false }) }
    g.drawBitmap(b, null, to, paint)
  }
  private val icons = HashMap<Int, Bitmap>()

  private fun string(g: Canvas, a: Card, b: Card) {
    val sag = min(90f, hypot(b.pinX - a.pinX, b.pinY - a.pinY) * 0.18f)
    val path = Path().apply {
      moveTo(a.pinX, a.pinY)
      quadTo((a.pinX + b.pinX) / 2, (a.pinY + b.pinY) / 2 + sag, b.pinX, b.pinY)
    }
    paint.style = Paint.Style.STROKE
    paint.strokeWidth = 2.5f
    paint.color = if (night) 0xffff5b4a.toInt() else 0xffc62828.toInt()
    g.drawPath(path, paint)
    paint.style = Paint.Style.FILL
  }

  private fun pushpin(g: Canvas, k: Card) {
    val (light, mid, dark) = ORB[k.color] ?: ORB["red"]!!
    paint.color = 0x55000000
    g.drawCircle(k.pinX + 1.5f, k.pinY + 3.5f, 10f, paint)
    paint.color = Color.BLACK
    paint.shader = RadialGradient(k.pinX - 3, k.pinY - 4, 15f, intArrayOf(light, mid, dark), floatArrayOf(0f, 0.5f, 1f), Shader.TileMode.CLAMP)
    g.drawCircle(k.pinX, k.pinY, 10f, paint)
    paint.shader = null
    paint.color = 0xccffffff.toInt()
    g.drawOval(RectF(k.pinX - 6, k.pinY - 7, k.pinX + 1, k.pinY - 2), paint)
  }

  private fun round(g: Canvas, w: Int, h: Int, r: Float) {
    val keep = Path().apply {
      fillType = Path.FillType.INVERSE_WINDING
      addRoundRect(RectF(0f, 0f, w.toFloat(), h.toFloat()), r, r, Path.Direction.CW)
    }
    g.drawPath(keep, Paint(Paint.ANTI_ALIAS_FLAG).apply { xfermode = PorterDuffXfermode(PorterDuff.Mode.CLEAR) })
  }

  private fun size(file: String): Pair<Int, Int>? {
    if (!File(file).isFile) return null
    val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(file, o)
    return if (o.outWidth > 0 && o.outHeight > 0) o.outWidth to o.outHeight else null
  }

  /** No bigger than needed: photos would fill the memory. */
  private fun decode(file: String, need: Int): Bitmap? {
    val (w, h) = size(file) ?: return null
    var n = 1
    while (min(w, h) / (n * 2) >= max(1, need)) n *= 2
    while (w.toLong() * h / (n * n) > 4_000_000) n *= 2
    return BitmapFactory.decodeFile(file, BitmapFactory.Options().apply { inSampleSize = n })
  }

  private fun cover(g: Canvas, b: Bitmap, to: RectF) {
    val k = min(b.width / to.width(), b.height / to.height())
    val w = (to.width() * k).toInt()
    val h = (to.height() * k).toInt()
    val x = (b.width - w) / 2
    val y = (b.height - h) / 2
    paint.color = Color.BLACK
    g.drawBitmap(b, Rect(x, y, x + w, y + h), to, paint)
  }

  companion object {
    private fun two(a: Long, b: Long) = a.toInt() to b.toInt()
    private fun three(a: Long, b: Long, c: Long) = Triple(a.toInt(), b.toInt(), c.toInt())
    private val PAPER = mapOf(
      "red" to two(0xffffd9d4, 0xffffc9c2), "blue" to two(0xffd8efff, 0xffc3e3fb), "green" to two(0xffddf8cf, 0xffc9f0b6),
      "yellow" to two(0xfffff9b8, 0xfffff07e), "purple" to two(0xffefe2ff, 0xffe1ccff), "grey" to two(0xffffffff, 0xfff0f0ec),
    )
    private val ORB = mapOf(
      "red" to three(0xffffb3a8, 0xffe0352a, 0xff7d1414), "blue" to three(0xffc5ecff, 0xff1f8fe6, 0xff0b3f80), "green" to three(0xffd4ffbf, 0xff3cb83a, 0xff135a17),
      "yellow" to three(0xfffff6b8, 0xfff0b400, 0xff7d5c00), "purple" to three(0xffecd6ff, 0xff8b3df0, 0xff3d1478), "grey" to three(0xffffffff, 0xff9aa8b8, 0xff46505c),
    )
  }
}
