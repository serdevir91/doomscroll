package com.erdevirlabs.doomscroll

import android.app.Activity
import android.app.Dialog
import android.content.res.ColorStateList
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.text.InputFilter
import android.text.InputType
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.BaseAdapter
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.GridView
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.SeekBar
import android.widget.TextView
import org.json.JSONArray
import org.json.JSONObject
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** What the screens need from the activity. */
interface Host {
    fun send(e: JSONObject): JSONObject
    fun view(what: String): Any
    fun go(screen: String)
    fun checkUpdate()
    fun signOut()
    fun openLink(url: String)
}

fun ev(t: String) = JSONObject().put("t", t)

private fun JSONArray.objects() = (0 until length()).map { getJSONObject(it) }

private fun scroll(act: Activity, content: LinearLayout) = ScrollView(act).apply {
    setBackgroundColor(Palette.bg)
    isVerticalScrollBarEnabled = false
    content.pad(18, 20)
    addView(content, FrameLayout.LayoutParams(MATCH, WRAP))
}

private fun Activity.card(vararg v: View, gap: Int = 12) =
    column(*v, gap = gap).apply { pad(16, 16); background = round(Palette.card, dp(14).toFloat()) }

private fun Activity.heading(s: String) = label(s, 17f, bold = true)

fun time(seconds: Double): String {
    val m = (seconds / 60).toInt()
    return if (m < 1) "${seconds.toInt()} s" else if (m < 60) "$m min" else "${m / 60} h ${m % 60} min"
}

// ------------------------------------------------------------------- profile

fun profileScreen(act: Activity, host: Host): View = with(act) {
    val p = host.view("profile") as JSONObject
    val avatar = Initial(this).apply { set(p.getString("name"), p.getInt("color")); size(76, 76) }
    val name = label(p.getString("name").ifEmpty { "Your profile" }, 22f, bold = true)
    val since = SimpleDateFormat("MMMM yyyy", Locale.ENGLISH).format(Date(p.getLong("since")))
    val handle = label((if (p.getString("handle").isEmpty()) "" else "@${p.getString("handle")}  ·  ") + "since $since", 14f, Palette.soft)
    val edit = icon(R.drawable.ic_edit, 22, Palette.text).pad(11, 11).size(44, 44).button("Edit profile", radius = 22) { host.go("edit") }
    val head = row(avatar, column(name, handle, gap = 6).fill(), edit, gap = 14)
    val bio = p.getString("bio")

    fun number(value: String, what: String) = column(label(value, 20f, bold = true), label(what, 13f, Palette.soft), gap = 4).fill()
    val numbers = card(
        row(number("${p.getLong("videos")}", "videos"), number(time(p.getDouble("seconds")), "watched"), p.getInt("streak").let { number("$it", if (it == 1) "day in a row" else "days in a row") }),
        Week(this, p.getJSONArray("week"), p.getLong("today")).size(MATCH, 74),
        gap = 18,
    )

    fun list(what: String, icon: Int) = column(icon(icon, 24, Palette.ACCENT), label("${p.getInt(what)}", 18f, bold = true),
        label(what.replaceFirstChar { it.uppercase() }, 13f, Palette.soft), gap = 6).fill().pad(14, 14)
        .button("$what, ${p.getInt(what)}", Palette.card, 14) { host.go("library:$what") }
    val lists = row(list("liked", R.drawable.ic_heart_on), list("saved", R.drawable.ic_save_on), list("history", R.drawable.ic_library_on), gap = 10)

    val tags = p.getJSONArray("tags")
    val taste = if (tags.length() == 0) label("Watch, like and skip a few videos. The tags you enjoy show up here.", 14f, Palette.soft)
    else label((0 until tags.length()).joinToString("   ") { tags.getString(it) }, 15f).apply { setLineSpacing(dp(6).toFloat(), 1f) }

    val mix = column(gap = 0)
    for (s in p.getJSONArray("sites").objects()) mix.addView(siteRow(act, host, s))

    val themes = listOf("system" to "System", "light" to "Light", "dark" to "Dark", "amoled" to "Black")
    val theme = row(*themes.map { (k, v) ->
        pill(v, p.getString("theme") == k) { host.send(ev("theme").put("value", k)); host.go("profile") }.fill().pad(4, 8)
    }.toTypedArray(), gap = 8)

    fun item(s: String, action: () -> Unit) = label(s, 15.5f).pad(16, 15).button(null, radius = 0, action = action)
    val version = packageManager.getPackageInfo(packageName, 0).versionName
    val rest = column(
        item("Reset what the mix has learned") {
            ask(act, "Reset your mix?", "Tags, creators and site scores start again from zero. Liked and saved videos stay.", "Reset") {
                host.send(ev("reset_taste")); host.go("profile")
            }
        },
        item("Clear watch history") {
            ask(act, "Clear watch history?", "The list of watched videos is deleted from this phone.", "Clear") { host.send(ev("clear_history")); host.go("profile") }
        },
        item("Sign out of all sites") {
            ask(act, "Sign out everywhere?", "TikTok, Instagram and YouTube are signed out in this app. Your Doomscroll profile stays.", "Sign out") { host.signOut() }
        },
        item("Check for updates  ·  $version") { host.checkUpdate() },
        item("Source code and help") { host.openLink("https://github.com/serdevir91/doomscroll") },
    ).apply { background = round(Palette.card, dp(14).toFloat()); clipToOutline = true }

    val parts = listOfNotNull(
        head, if (bio.isEmpty()) null else label(bio, 15f), numbers, lists,
        card(heading("Your taste"), taste),
        card(heading("Your mix"), label("The share follows what you watch, skip and like. Slide a site up, or to the left end to turn it off.", 13.5f, Palette.soft), mix),
        card(heading("Theme"), theme), rest,
        label("Everything here stays on this phone. ERDEVIR LABS", 12.5f, Palette.soft).apply { gravity = Gravity.CENTER; pad(0, 6) },
    )
    scroll(act, column(*parts.toTypedArray(), gap = 16))
}

private fun siteRow(act: Activity, host: Host, s: JSONObject): View = with(act) {
    val site = s.getString("site")
    val color = Palette.site(site)
    val dot = View(this).apply { background = round(color, dp(5).toFloat()); size(10, 10) }
    val note = label("", 13f, Palette.soft)
    val share = label("", 15f, bold = true)
    fun fill(o: JSONObject) {
        share.text = if (o.getDouble("boost") == 0.0) "off" else "${Math.round(o.getDouble("share") * 100)} %"
        note.text = siteNote(o)
    }
    fill(s)
    val needs = s.getString("status") in listOf("ask", "stuck")
    val connect = if (s.getBoolean("signed") && !needs) pill("Open", false) { host.send(ev("open_site").put("site", site)) }
    else if (needs && s.getString("status") == "ask") pill("Answer", true) { host.send(ev("open_site").put("site", site)) }
    else pill("Connect", needs) { host.send(ev("sign_in").put("site", site)) }
    val slider = SeekBar(this).apply {
        max = 8
        progress = Math.round(s.getDouble("boost") * 4).toInt()
        progressTintList = ColorStateList.valueOf(color)
        progressBackgroundTintList = ColorStateList.valueOf(Palette.soft)
        thumbTintList = ColorStateList.valueOf(color)
        contentDescription = "Share of ${s.getString("label")}"
        setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
            override fun onProgressChanged(b: SeekBar, v: Int, user: Boolean) {
                if (!user) return
                host.send(ev("boost").put("site", site).put("value", v / 4.0))
                // The other sites' shares change too.
                val all = (host.view("profile") as JSONObject).getJSONArray("sites").objects()
                val group = b.parent.parent as? ViewGroup ?: return
                all.forEachIndexed { i, o -> @Suppress("UNCHECKED_CAST") (group.getChildAt(i)?.tag as? (JSONObject) -> Unit)?.invoke(o) }
                all.first { it.getString("site") == site }.let { b.progress = Math.round(it.getDouble("boost") * 4).toInt() }
            }
            override fun onStartTrackingTouch(b: SeekBar) {}
            override fun onStopTrackingTouch(b: SeekBar) {}
        })
    }
    column(row(dot, column(label(s.getString("label"), 15.5f, bold = true), note, gap = 4).fill(), share, connect, gap = 12), slider, gap = 4).apply {
        tag = ::fill
        pad(0, 8)
    }
}

private fun siteNote(o: JSONObject) = when (o.getString("status")) {
    "off" -> "Turned off"
    "ask" -> "Waits for your answer"
    "stuck" -> if (o.getBoolean("signed")) "Stopped. Open it once." else "Needs you to connect"
    "loading" -> "Loading"
    else -> if (o.getBoolean("signed")) "Connected  ·  ${o.getLong("videos")} videos" else "Plays without your account"
}

/** Watch time of the last seven days. */
private class Week(act: Activity, private val v: JSONArray, private val today: Long) : View(act) {
    private val p = Paint(Paint.ANTI_ALIAS_FLAG).apply { textAlign = Paint.Align.CENTER; textSize = act.resources.displayMetrics.scaledDensity * 11.5f }

    init { contentDescription = "Watch time of the last 7 days: " + (0 until v.length()).joinToString { time(v.getDouble(it)) } }

    override fun onDraw(c: Canvas) {
        val top = (0 until v.length()).maxOf { v.getDouble(it) }.coerceAtLeast(60.0)
        val w = width / 7f
        val h = height - dp(18).toFloat()
        for (i in 0 until 7) {
            val x = w * i + w / 2
            val bar = (h * v.getDouble(i) / top).toFloat().coerceAtLeast(dp(3).toFloat())
            p.color = if (i == 6) Palette.ACCENT else (Palette.ACCENT and 0x00FFFFFF) or 0x66000000
            c.drawRoundRect(x - dp(9), h - bar, x + dp(9), h, dp(4).toFloat(), dp(4).toFloat(), p)
            p.color = Palette.soft
            // Day 0 was a Thursday.
            c.drawText("TFSSMTW"[((today - 6 + i) % 7).toInt()].toString(), x, height - dp(2).toFloat(), p)
        }
    }
}

// ------------------------------------------------------------------- library

fun libraryScreen(act: Activity, host: Host, what: String): View = with(act) {
    val list = (host.view(what) as JSONArray).objects().toMutableList()
    val tabs = row(*listOf("liked", "saved", "history").map { t ->
        pill(t.replaceFirstChar { it.uppercase() }, t == what) { host.go("library:$t") }.fill()
    }.toTypedArray(), gap = 8).apply { pad(18, 14) }
    val empty = label(when (what) {
        "liked" -> "Double-tap a video to like it. It will wait for you here."
        "saved" -> "Tap the bookmark on a video to save it here."
        else -> "Videos you watch show up here."
    }, 15.5f, Palette.soft).apply { gravity = Gravity.CENTER; pad(40, 0) }
    val grid = GridView(this).apply {
        numColumns = 3
        horizontalSpacing = dp(3); verticalSpacing = dp(3)
        isVerticalScrollBarEnabled = false
        selector = android.graphics.drawable.ColorDrawable(0x33FFFFFF)
    }
    val adapter = object : BaseAdapter() {
        override fun getCount() = list.size
        override fun getItem(i: Int) = list[i]
        override fun getItemId(i: Int) = i.toLong()
        override fun getView(i: Int, old: View?, parent: ViewGroup): View = (old as? Tile ?: Tile(act)).apply { bind(list[i]) }
    }
    grid.adapter = adapter
    grid.setOnItemClickListener { _, _, i, _ ->
        host.send(ev("play").put("site", list[i].getString("site")).put("url", list[i].getString("url"))); host.go("feed")
    }
    grid.setOnItemLongClickListener { _, _, i, _ ->
        val v = list[i]
        ask(act, "Remove this video?", "It leaves your ${if (what == "history") "history" else "$what videos"}.", "Remove") {
            host.send(ev("remove").put("list", what).put("url", v.getString("url")))
            list.remove(v); adapter.notifyDataSetChanged()
            if (list.isEmpty()) host.go("library:$what")
        }
        true
    }
    LinearLayout(this).apply {
        orientation = LinearLayout.VERTICAL
        setBackgroundColor(Palette.bg)
        addView(tabs, LinearLayout.LayoutParams(MATCH, WRAP))
        addView(if (list.isEmpty()) empty else grid, LinearLayout.LayoutParams(MATCH, 0, 1f))
    }
}

private class Tile(act: Activity) : FrameLayout(act) {
    private val image = ImageView(act).apply { scaleType = ImageView.ScaleType.CENTER_CROP }
    private val caption = act.label("", 12f, Color.WHITE).apply { maxLines = 5; alpha = 0.85f; pad(8, 10) }
    private val author = act.label("", 12f, Color.WHITE, true).apply { maxLines = 1; setShadowLayer(4f, 0f, 1f, Color.BLACK) }
    private val dot = View(act).size(8, 8)

    init {
        setBackgroundColor(0xFF24242B.toInt())
        addView(caption, frame(MATCH, WRAP))
        addView(image, frame(MATCH, MATCH))
        addView(act.row(dot, author, gap = 5).apply { pad(7, 7) }, frame(MATCH, WRAP, Gravity.BOTTOM))
    }

    override fun onMeasure(w: Int, h: Int) = super.onMeasure(w, MeasureSpec.makeMeasureSpec(MeasureSpec.getSize(w) * 3 / 2, MeasureSpec.EXACTLY))

    fun bind(v: JSONObject) {
        caption.text = v.optString("caption")
        author.text = v.optString("author").let { if (it.isEmpty()) "" else "@$it" }
        dot.background = round(Palette.site(v.optString("site")), dp(4).toFloat())
        contentDescription = "Video by ${v.optString("author")}: ${v.optString("caption")}"
        Images.show(image, v.optString("poster"), dp(130))
    }
}

// ------------------------------------------------------------- edit, welcome

fun editScreen(act: Activity, host: Host, first: Boolean): View = with(act) {
    val p = host.view("profile") as JSONObject
    var color = p.getInt("color")
    val avatar = Initial(this)
    fun field(hint: String, value: String, max: Int, type: Int) = EditText(this).apply {
        this.hint = hint
        setText(value)
        setTextColor(Palette.text); setHintTextColor(Palette.soft)
        textSize = 16f
        inputType = type
        filters = arrayOf(InputFilter.LengthFilter(max))
        pad(14, 13)
        background = round(Palette.card, dp(10).toFloat())
    }
    val words = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_WORDS
    val name = field("Name", p.getString("name"), 40, words)
    val handle = field("Handle", p.getString("handle"), 24, InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS)
    val bio = field("About you", p.getString("bio"), 120, InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES)
    val colors = row(gap = 0)
    fun draw() {
        avatar.set(name.text.toString(), color)
        for (i in 0 until colors.childCount) colors.getChildAt(i).let { it.alpha = if (i == color) 1f else 0.4f; it.isSelected = i == color }
    }
    Palette.AVATARS.forEachIndexed { i, c ->
        val v = View(this).button("Colour ${i + 1}", c, 17) { color = i; draw() }
        colors.addView(v, LinearLayout.LayoutParams(dp(34), dp(34)).apply { marginEnd = dp(12) })
    }
    name.addTextChangedListener(object : android.text.TextWatcher {
        override fun afterTextChanged(s: android.text.Editable) = draw()
        override fun beforeTextChanged(s: CharSequence, a: Int, b: Int, c: Int) {}
        override fun onTextChanged(s: CharSequence, a: Int, b: Int, c: Int) {}
    })
    draw()
    fun save() {
        host.send(ev("profile").put("name", name.text.toString()).put("handle", handle.text.toString()).put("bio", bio.text.toString()).put("color", color))
        host.go(if (first) "connect" else "profile")
    }
    val content = if (first) column(
        label("Doomscroll", 30f, Palette.ACCENT, true),
        label("TikTok, Instagram and YouTube Shorts in one feed, with one look and a mix that learns what you like.", 16f, Palette.soft).apply { setLineSpacing(dp(3).toFloat(), 1f) },
        label("Make your profile", 20f, bold = true).pad(0, 6),
        row(avatar.size(72, 72), colors, gap = 18), name,
        label("It stays on this phone. You need no account with us.", 13.5f, Palette.soft),
        pill("Continue", true) { save() }, gap = 18,
    ) else column(
        row(back(host, "profile"), label("Edit profile", 20f, bold = true), gap = 6),
        row(avatar.size(72, 72), colors, gap = 18), name, handle, bio, pill("Save", true) { save() }, gap = 16,
    )
    scroll(act, content).apply { if (first) content.pad(24, 48) }
}

private fun Activity.back(host: Host, to: String) =
    icon(R.drawable.ic_back, 24, Palette.text).pad(10, 10).size(44, 44).button("Back", radius = 22) { host.go(to) }

/** Second step of the welcome: the three sites. */
fun connectScreen(act: Activity, host: Host): View = with(act) {
    val rows = column(gap = 0)
    for (s in (host.view("profile") as JSONObject).getJSONArray("sites").objects()) {
        val site = s.getString("site")
        val dot = View(this).apply { background = round(Palette.site(site), dp(5).toFloat()); size(10, 10) }
        val action = when {
            s.getString("status") == "ask" -> pill("Answer", true) { host.send(ev("open_site").put("site", site)) }
            s.getBoolean("signed") -> icon(R.drawable.ic_check, 24, 0xFF10B981.toInt())
            else -> pill("Connect", false) { host.send(ev("sign_in").put("site", site)) }
        }
        rows.addView(row(dot, column(label(s.getString("label"), 16f, bold = true), label(siteNote(s), 13.5f, Palette.soft), gap = 4).fill(), action, gap = 12).apply { pad(0, 10) })
    }
    val content = column(
        label("Connect your accounts", 24f, bold = true),
        label("You sign in on each site's own page. Doomscroll never sees your password. With your account a site shows your own feed; without it, most stop after a few videos.", 15.5f, Palette.soft).apply { setLineSpacing(dp(3).toFloat(), 1f) },
        card(rows), pill("Start watching", true) { host.send(ev("finish")); host.go("feed") }, gap = 20,
    )
    scroll(act, content).apply { content.pad(24, 48) }
}

// ------------------------------------------------------------------- dialogs

private fun sheet(act: Activity, content: LinearLayout, dark: Boolean = Palette.dark) = Dialog(act, android.R.style.Theme_Translucent_NoTitleBar).apply {
    content.background = round(if (dark) 0xFF1B1B21.toInt() else Color.WHITE, act.dp(16).toFloat())
    setContentView(FrameLayout(act).apply {
        setOnClickListener { dismiss() }
        addView(content.apply { isClickable = true }, frame(MATCH, WRAP, Gravity.BOTTOM).apply { setMargins(act.dp(10), 0, act.dp(10), act.dp(10)) })
        fitsSystemWindows = true
    })
    window?.run {
        addFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND)
        setDimAmount(0.5f)
        setLayout(MATCH, MATCH)
        setWindowAnimations(android.R.style.Animation_InputMethod)
    }
}

fun ask(act: Activity, title: String, text: String, yes: String, action: () -> Unit) = with(act) {
    lateinit var d: Dialog
    val buttons = row(pill("Cancel", false) { d.dismiss() }.fill(), pill(yes, true) { d.dismiss(); action() }.fill(), gap = 10)
    d = sheet(act, column(label(title, 19f, bold = true), label(text, 15f, Palette.soft).apply { setLineSpacing(dp(3).toFloat(), 1f) }, buttons, gap = 14).apply { pad(20, 20) })
    d.show()
}

class Choice(val icon: Int, val text: String, val action: () -> Unit)

/** Menu over the video, so it is always dark. */
fun menu(act: Activity, choices: List<Choice>) = with(act) {
    lateinit var d: Dialog
    val rows = choices.map { c ->
        row(icon(c.icon, 24, Color.WHITE), label(c.text, 16f, Color.WHITE), gap = 16).apply { pad(20, 15); button(c.text, radius = 0) { d.dismiss(); c.action() } }
    }
    d = sheet(act, column(*rows.toTypedArray()).apply { pad(0, 8) }, true)
    d.show()
}

/** Short message at the top; it leaves by itself. */
class Notice(act: Activity) : TextView(act) {
    init {
        setTextColor(Color.WHITE); textSize = 14.5f; gravity = Gravity.CENTER
        pad(18, 12)
        background = round(0xF026262E.toInt(), dp(12).toFloat())
        visibility = GONE
        maxWidth = resources.displayMetrics.widthPixels - dp(120)
        accessibilityLiveRegion = ACCESSIBILITY_LIVE_REGION_POLITE
    }

    fun show(s: String) {
        text = s
        animate().cancel()
        visibility = VISIBLE; alpha = 0f; translationY = -dp(12).toFloat()
        animate().alpha(1f).translationY(0f).setStartDelay(0).setDuration(180).withEndAction {
            animate().alpha(0f).setStartDelay(3200).setDuration(250).withEndAction { visibility = GONE }.start()
        }.start()
    }
}
