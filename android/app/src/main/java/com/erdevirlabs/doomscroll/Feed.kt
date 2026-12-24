package com.erdevirlabs.doomscroll

import android.annotation.SuppressLint
import android.app.Activity
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.drawable.GradientDrawable
import android.text.TextUtils
import android.view.GestureDetector
import android.view.Gravity
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.VelocityTracker
import android.view.View
import android.view.ViewConfiguration
import android.view.animation.OvershootInterpolator
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import org.json.JSONObject
import kotlin.math.abs

/** Our controls over every video, the same for all three sites, and the swipe. */
@SuppressLint("ViewConstructor")
class Feed(private val act: Activity, private val pages: Pages, private val send: (JSONObject) -> Unit, private val more: () -> Unit) :
    FrameLayout(act) {

    private val shadow = 0x99000000.toInt()
    private val avatar = ImageView(act).apply { scaleType = ImageView.ScaleType.CENTER_CROP; setBackgroundColor(0x33FFFFFF); rounded(-1f) }
    private val title = text(16f, true).apply { maxLines = 1; ellipsize = TextUtils.TruncateAt.END }
    private val dot = View(act)
    private val from = text(12.5f, false)
    private val caption = text(14.5f, false).apply { maxLines = 2; ellipsize = TextUtils.TruncateAt.END }
    private val likes = text(12f, true)
    private val comments = text(12f, true)
    private val heart = act.icon(R.drawable.ic_heart, 32, Color.WHITE)
    private val mark = act.icon(R.drawable.ic_save, 32, Color.WHITE)
    private val sound = act.icon(R.drawable.ic_sound, 24, Color.WHITE)
    private val play = act.icon(R.drawable.ic_play, 76, 0xCCFFFFFF.toInt()).apply { visibility = GONE }
    private val burst = act.icon(R.drawable.ic_heart_on, 110, Palette.ACCENT).apply { alpha = 0f }
    private val spinner = ProgressBar(act).apply { indeterminateTintList = android.content.res.ColorStateList.valueOf(0xAAFFFFFF.toInt()) }
    /** An ad keeps its own page one tap away. */
    private val ad = act.pill("Open ad", true) { send(JSONObject().put("t", "open_site").put("site", site)) }.apply { visibility = GONE }
    private var site = ""
    private val bar = Progress()
    private val info: LinearLayout
    private val rail: LinearLayout
    private val top: LinearLayout
    /** Moves with the video. */
    private val sheet = FrameLayout(act)
    private var key = ""
    private var liked = false
    private var saved = false
    private var mode = ""

    private fun text(size: Float, bold: Boolean) = act.label("", size, Color.WHITE, bold).apply { setShadowLayer(4f, 0f, 1f, shadow) }
    private fun event(t: String) = send(JSONObject().put("t", t))

    init {
        dot.size(8, 8)
        avatar.size(38, 38)
        val names = act.column(title.size(WRAP, WRAP), act.row(dot, from, gap = 6).size(WRAP, WRAP), gap = 4)
        val who = act.row(avatar, names, gap = 10).apply { button(null, radius = 10) { event("author") } }
        info = act.column(who, caption, ad.size(WRAP, WRAP), gap = 10).apply { pad(14, 0) }
        (who.layoutParams as LinearLayout.LayoutParams).width = WRAP
        caption.setOnClickListener { caption.maxLines = if (caption.maxLines == 2) 12 else 2 }

        fun action(icon: View, count: TextView?, name: String, act2: () -> Unit) = act.column(icon, *(count?.let { arrayOf(it) } ?: arrayOf()), gap = 3).apply {
            gravity = Gravity.CENTER_HORIZONTAL
            pad(8, 8)
            count?.gravity = Gravity.CENTER
            minimumWidth = dp(56)
            button(name, radius = 12, action = act2)
        }
        rail = act.column(
            action(heart, likes, "Like") { event("like") },
            action(act.icon(R.drawable.ic_comment, 30, Color.WHITE), comments, "Comments") { event("comments") },
            action(mark, null, "Save") { event("save") },
            action(act.icon(R.drawable.ic_share, 28, Color.WHITE), null, "Share") { event("share") },
            action(act.icon(R.drawable.ic_more, 28, Color.WHITE), null, "More") { more() },
        )
        top = act.row(sound.apply { pad(12, 12); size(48, 48); button("Sound", radius = 24) { event("mute") } })

        val scrim = View(act).apply {
            background = GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, intArrayOf(0, 0xB3000000.toInt()))
        }
        sheet.addView(scrim, frame(MATCH, dp(260), Gravity.BOTTOM))
        sheet.addView(info, frame(MATCH, WRAP, Gravity.BOTTOM).apply { marginEnd = dp(68); bottomMargin = dp(18) })
        sheet.addView(rail, frame(WRAP, WRAP, Gravity.BOTTOM or Gravity.END).apply { bottomMargin = dp(12); marginEnd = dp(4) })
        sheet.addView(play, frame(dp(76), dp(76), Gravity.CENTER))
        addView(sheet, frame(MATCH, MATCH))
        addView(top, frame(WRAP, WRAP, Gravity.TOP or Gravity.END))
        addView(spinner, frame(dp(36), dp(36), Gravity.CENTER))
        addView(burst, frame(dp(110), dp(110)))
        addView(bar, frame(MATCH, dp(16), Gravity.BOTTOM))
    }

    fun insets(topPx: Int) { (top.layoutParams as LayoutParams).topMargin = topPx + dp(4); top.requestLayout() }

    fun render(ui: JSONObject) {
        val m = ui.optString("mode")
        if (m != mode) {
            mode = m
            // Stops the end of `leave`, which would put the texts back in place.
            if (m == "feed") { sheet.animate().cancel(); if (!dragging) sheet.translationY = 0f; sheet.animate().alpha(1f).setDuration(160).withLayer().start() } else { sheet.animate().cancel(); sheet.alpha = 0f }
        }
        waits = if (m == "loading" || (m == "feed" && !ui.optBoolean("loaded"))) waits + 1 else 0
        // A short wait shows nothing; a sign that flashes looks slower than none.
        spinner.visibility = if (waits > 2) VISIBLE else GONE
        sound.setImageResource(if (ui.optBoolean("muted")) R.drawable.ic_mute else R.drawable.ic_sound)
        if (m != "feed") return
        val k = ui.optString("key")
        if (k != key) { key = k; caption.maxLines = 2; sheet.translationY = 0f }
        site = ui.optString("site")
        ad.visibility = if (ui.optBoolean("ad")) VISIBLE else GONE
        title.visibility = if (ui.optString("title").isEmpty()) GONE else VISIBLE
        put(title, ui.optString("title").let { if (it == ui.optString("author") && it.isNotEmpty()) "@$it" else it })
        put(from, listOf(ui.optString("label"), ui.optString("badge")).filter { it.isNotEmpty() }.joinToString("  ·  "))
        if (dot.tag != site) { dot.tag = site; dot.background = round(Palette.site(site), dp(4).toFloat()) }
        put(caption, ui.optString("caption"))
        caption.visibility = if (caption.text.isEmpty()) GONE else VISIBLE
        put(likes, ui.optString("likes").ifEmpty { "Like" })
        put(comments, ui.optString("comments"))
        avatar.visibility = if (ui.optString("avatar").isEmpty()) GONE else VISIBLE
        Images.show(avatar, ui.optString("avatar"), dp(38))
        ui.optBoolean("liked").let { if (it != liked) { liked = it; heart.setImageResource(if (it) R.drawable.ic_heart_on else R.drawable.ic_heart); heart.setColorFilter(if (it) Palette.ACCENT else Color.WHITE) } }
        ui.optBoolean("saved").let { if (it != saved) { saved = it; mark.setImageResource(if (it) R.drawable.ic_save_on else R.drawable.ic_save) } }
        play.visibility = if (paused(ui)) VISIBLE else GONE
        bar.set(ui.optDouble("progress", 0.0).toFloat())
    }

    /** Sites pause for a moment while they load; only a lasting pause shows the sign. */
    private var waits = 0
    private var pausedPolls = 0
    private fun paused(ui: JSONObject): Boolean {
        pausedPolls = if (ui.optBoolean("paused")) pausedPolls + 1 else 0
        return pausedPolls > 4
    }

    private fun put(v: TextView, s: String) { if (v.text.toString() != s) v.text = s }

    // ---------------------------------------------------------------- gestures

    private val slop = ViewConfiguration.get(act).scaledTouchSlop
    private var downX = 0f
    private var downY = 0f
    private var up = false
    private var dragging = false
    private var speed: VelocityTracker? = null

    private val taps = GestureDetector(act, object : GestureDetector.SimpleOnGestureListener() {
        override fun onDown(e: MotionEvent) = true
        override fun onSingleTapConfirmed(e: MotionEvent): Boolean { pausedPolls = 4; event("toggle"); return true }
        override fun onDoubleTap(e: MotionEvent): Boolean {
            send(JSONObject().put("t", "like").put("only_on", true))
            performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
            burst.x = e.x - burst.width / 2; burst.y = e.y - burst.height * 0.8f
            burst.alpha = 1f; burst.scaleX = 0.3f; burst.scaleY = 0.3f
            burst.animate().scaleX(1f).scaleY(1f).setInterpolator(OvershootInterpolator()).setDuration(260).withEndAction {
                burst.animate().alpha(0f).setStartDelay(180).setDuration(200).withEndAction { burst.animate().startDelay = 0 }.start()
            }.start()
            return true
        }
        override fun onLongPress(e: MotionEvent) { if (!dragging) { performHapticFeedback(HapticFeedbackConstants.LONG_PRESS); more() } }
    })

    override fun onInterceptTouchEvent(e: MotionEvent): Boolean {
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> { downX = e.x; downY = e.y; dragging = false }
            MotionEvent.ACTION_MOVE -> if (starts(e)) return true
        }
        return false
    }

    private fun starts(e: MotionEvent): Boolean {
        val dy = e.y - downY
        if (dragging || mode != "feed" || pages.sliding || abs(dy) < slop || abs(dy) < abs(e.x - downX)) return dragging
        dragging = true
        up = dy < 0
        downY = e.y
        speed = VelocityTracker.obtain()
        event(JSONObject().put("t", "drag").put("up", up))
        pages.hold(e.x, e.y)
        return true
    }

    private fun event(o: JSONObject) = send(o)

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(e: MotionEvent): Boolean {
        if (e.actionMasked == MotionEvent.ACTION_DOWN) { downX = e.x; downY = e.y; dragging = false }
        if (!dragging) taps.onTouchEvent(e)
        if (e.actionMasked == MotionEvent.ACTION_MOVE && !dragging && starts(e)) {
            val cancel = MotionEvent.obtain(e).apply { action = MotionEvent.ACTION_CANCEL }
            taps.onTouchEvent(cancel); cancel.recycle()
        }
        if (!dragging) return true
        speed?.addMovement(e)
        val dy = (e.y - downY).let { if (up) minOf(it, 0f) else maxOf(it, 0f) }
        when (e.actionMasked) {
            MotionEvent.ACTION_MOVE -> { pages.drag(dy); sheet.translationY = dy }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                speed?.computeCurrentVelocity(1000)
                val v = speed?.yVelocity ?: 0f
                speed?.recycle(); speed = null
                dragging = false
                val far = abs(dy) > height * 0.22f || (abs(v) > dp(450) && (v < 0) == up && abs(dy) > dp(24))
                val commit = e.actionMasked == MotionEvent.ACTION_UP && far && (up || canGoBack)
                if (!commit) { pages.release(); sheet.animate().translationY(0f).setDuration(230).start() }
                event(JSONObject().put("t", "drop").put("up", up).put("commit", commit).put("felt", pages.inside))
            }
        }
        return true
    }

    var canGoBack = false

    /** The video leaves; its texts go with it. */
    fun leave() { sheet.animate().alpha(0f).setDuration(120).withLayer().withEndAction { sheet.translationY = 0f }.start(); mode = "" }

    /** Thin progress line; drag along it to seek. */
    private inner class Progress : View(act) {
        private val paint = Paint()
        private var part = 0f
        private var held = false

        fun set(p: Float) { if (!held && abs(p - part) > 0.001f) { part = p; invalidate() } }

        override fun onDraw(c: Canvas) {
            val h = dp(if (held) 5 else 2).toFloat()
            paint.color = 0x40FFFFFF
            c.drawRect(0f, height - h, width.toFloat(), height.toFloat(), paint)
            paint.color = Color.WHITE
            c.drawRect(0f, height - h, width * part.coerceIn(0f, 1f), height.toFloat(), paint)
        }

        @SuppressLint("ClickableViewAccessibility")
        override fun onTouchEvent(e: MotionEvent): Boolean {
            if (mode != "feed") return false
            held = e.actionMasked != MotionEvent.ACTION_UP && e.actionMasked != MotionEvent.ACTION_CANCEL
            part = (e.x / width).coerceIn(0f, 1f)
            invalidate()
            if (e.actionMasked == MotionEvent.ACTION_UP) event(JSONObject().put("t", "seek").put("part", part.toDouble()))
            return true
        }
    }
}
