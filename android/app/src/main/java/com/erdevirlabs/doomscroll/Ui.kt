package com.erdevirlabs.doomscroll

import android.content.Context
import android.content.res.Configuration
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.content.res.ColorStateList
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView

/** Colours of the app screens. The feed itself is always black. */
object Palette {
    const val ACCENT = 0xFFFF3B5C.toInt()
    val AVATARS = intArrayOf(ACCENT, 0xFF7C5CFF.toInt(), 0xFF0EA5E9.toInt(), 0xFF10B981.toInt(), 0xFFF59E0B.toInt(), 0xFF64748B.toInt(),
        0xFFDB2777.toInt(), 0xFF4F46E5.toInt(), 0xFF0F766E.toInt(), 0xFF65A30D.toInt(), 0xFFB45309.toInt(), 0xFF27272A.toInt())
    /** The colours after these belong to supporters. */
    const val FREE = 6

    var dark = true; private set
    var bg = 0; private set
    var card = 0; private set
    var text = 0; private set
    var soft = 0; private set

    fun apply(c: Context, theme: String) {
        val night = c.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
        dark = theme == "dark" || theme == "amoled" || (theme != "light" && night)
        bg = if (!dark) 0xFFF6F6F8.toInt() else if (theme == "amoled") Color.BLACK else 0xFF0F0F13.toInt()
        card = if (!dark) Color.WHITE else if (theme == "amoled") 0xFF101013.toInt() else 0xFF1B1B21.toInt()
        text = if (dark) 0xFFF4F4F6.toInt() else 0xFF15151A.toInt()
        soft = if (dark) 0xFF9A9AA5.toInt() else 0xFF62626C.toInt()
    }

    fun site(site: String) = when (site) {
        "tiktok" -> 0xFF25F4EE.toInt()
        "reels" -> 0xFFE1306C.toInt()
        else -> 0xFFFF3B30.toInt()
    }
}

fun Context.dp(v: Int): Int = Math.round(v * resources.displayMetrics.density)
fun View.dp(v: Int): Int = context.dp(v)

const val MATCH = ViewGroup.LayoutParams.MATCH_PARENT
const val WRAP = ViewGroup.LayoutParams.WRAP_CONTENT

fun Context.label(s: CharSequence, size: Float, color: Int = Palette.text, bold: Boolean = false) = TextView(this).apply {
    text = s
    textSize = size
    setTextColor(color)
    includeFontPadding = false
    if (bold) typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
}

fun Context.icon(res: Int, size: Int, color: Int) = ImageView(this).apply {
    setImageResource(res)
    setColorFilter(color)
    layoutParams = LinearLayout.LayoutParams(dp(size), dp(size))
}

fun round(color: Int, radius: Float) = GradientDrawable().apply { setColor(color); cornerRadius = radius }

/** Makes a view a button with touch feedback and a name for screen readers. */
fun <T : View> T.button(name: String?, bg: Int = Color.TRANSPARENT, radius: Int = 10, action: () -> Unit): T {
    val r = dp(radius).toFloat()
    val touch = if (Palette.dark) 0x33FFFFFF else 0x22000000
    background = RippleDrawable(ColorStateList.valueOf(touch), round(bg, r), round(Color.WHITE, r))
    isClickable = true
    isFocusable = true
    name?.let { contentDescription = it }
    accessibilityDelegate = object : View.AccessibilityDelegate() {
        override fun onInitializeAccessibilityNodeInfo(host: View, info: android.view.accessibility.AccessibilityNodeInfo) {
            super.onInitializeAccessibilityNodeInfo(host, info)
            info.className = "android.widget.Button"
        }
    }
    setOnClickListener { action() }
    return this
}

fun Context.row(vararg views: View, gap: Int = 0) = LinearLayout(this).apply {
    gravity = Gravity.CENTER_VERTICAL
    views.forEachIndexed { i, v ->
        val p = (v.layoutParams as? LinearLayout.LayoutParams) ?: LinearLayout.LayoutParams(WRAP, WRAP)
        if (i > 0) p.marginStart = dp(gap)
        addView(v, p)
    }
}

fun Context.column(vararg views: View, gap: Int = 0) = LinearLayout(this).apply {
    orientation = LinearLayout.VERTICAL
    views.forEachIndexed { i, v ->
        val p = (v.layoutParams as? LinearLayout.LayoutParams) ?: LinearLayout.LayoutParams(MATCH, WRAP)
        if (i > 0) p.topMargin = dp(gap)
        addView(v, p)
    }
}

/** Takes the free width of a row. */
fun <T : View> T.fill(): T { layoutParams = LinearLayout.LayoutParams(0, WRAP, 1f); return this }
fun <T : View> T.size(w: Int, h: Int): T {
    layoutParams = LinearLayout.LayoutParams(if (w > 0) dp(w) else w, if (h > 0) dp(h) else h); return this
}
fun <T : View> T.pad(h: Int, v: Int): T { setPadding(dp(h), dp(v), dp(h), dp(v)); return this }

fun Context.pill(text: String, filled: Boolean, action: () -> Unit) =
    label(text, 14f, if (filled) Color.WHITE else Palette.text, true).apply {
        gravity = Gravity.CENTER
        minHeight = dp(40)
        pad(16, 8)
        button(null, if (filled) Palette.ACCENT else (if (Palette.dark) 0x1FFFFFFF else 0x14000000), 10, action)
    }

fun frame(w: Int, h: Int, gravity: Int = Gravity.TOP or Gravity.START) = FrameLayout.LayoutParams(w, h, gravity)

/** Round avatar: the user's initial on their colour. */
class Initial(c: Context) : View(c) {
    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val letter = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.WHITE; textAlign = Paint.Align.CENTER; typeface = Typeface.create("sans-serif-medium", Typeface.BOLD)
    }
    private val edge = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; color = 0 }
    private var text = "D"

    /** Thin circle that marks the open screen; 0 draws none. */
    fun ring(color: Int) { edge.color = color; invalidate() }

    fun set(name: String, color: Int) {
        text = name.trim().ifEmpty { "D" }.let { it.substring(0, it.offsetByCodePoints(0, 1)) }.uppercase()
        fill.color = Palette.AVATARS[color.coerceIn(0, Palette.AVATARS.size - 1)]
        invalidate()
    }

    override fun onDraw(c: Canvas) {
        var r = minOf(width, height) / 2f
        if (edge.color ushr 24 != 0) {
            edge.strokeWidth = dp(2).toFloat()
            c.drawCircle(width / 2f, height / 2f, r - edge.strokeWidth / 2, edge)
            r -= dp(3)
        }
        c.drawCircle(width / 2f, height / 2f, r, fill)
        letter.textSize = r * 0.95f
        c.drawText(text, width / 2f, height / 2f - (letter.ascent() + letter.descent()) / 2, letter)
    }
}
