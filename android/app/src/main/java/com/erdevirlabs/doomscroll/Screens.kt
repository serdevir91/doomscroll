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
import android.widget.AbsListView
import android.widget.BaseAdapter
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.GridView
import android.widget.HorizontalScrollView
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

val NAMES = linkedMapOf("tiktok" to "TikTok", "reels" to "Instagram", "shorts" to "YouTube")

/** What the screens need from the activity. */
interface Host {
    fun send(e: JSONObject): JSONObject
    fun view(what: String): Any
    fun go(screen: String)
    val shop: Shop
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
    val name = row(label(p.getString("name").ifEmpty { "Your profile" }, 22f, bold = true), gap = 8).apply {
        if (host.shop.open && host.shop.owned) addView(label("Supporter", 12f, Color.WHITE, true).pad(8, 4).apply { background = round(Palette.ACCENT, dp(8).toFloat()) },
            LinearLayout.LayoutParams(WRAP, WRAP).apply { marginStart = dp(8) })
    }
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
    val rest = column(*listOfNotNull(
        if (host.shop.open) item(if (host.shop.owned) "You are a supporter" else "Become a supporter") { host.go("supporter") } else null,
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
        if (host.shop.open) item("Rate Doomscroll") { host.shop.rate(true) } else item("Source code and help") { host.openLink("https://github.com/serdevir91/doomscroll") },
        item("Privacy") { host.openLink("https://serdevir91.github.io/doomscroll/privacy.html") },
    ).toTypedArray()).apply { background = round(Palette.card, dp(14).toFloat()); clipToOutline = true }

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
    val several = s.getJSONArray("accounts").length() > 1
    val connect = if ((s.getBoolean("signed") && !needs) || several) pill("Accounts", false) { accounts(act, host, site) }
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
    else -> if (o.getBoolean("signed")) o.getString("me").let { if (it.isEmpty()) "Connected" else "@$it" } + "  ·  ${o.getLong("videos")} videos"
        else "Plays without your account"
}

/** The accounts of one site: change between them, add one, sign out. */
fun accounts(act: Activity, host: Host, site: String) = with(act) {
    val s = (host.view("profile") as JSONObject).getJSONArray("sites").objects().first { it.getString("site") == site }
    val label = s.getString("label")
    val active = s.getInt("active")
    val list = s.getJSONArray("accounts").objects()
    fun name(i: Int, o: JSONObject) = o.getString("name").let { if (it.isEmpty()) "$label account ${i + 1}" else "@$it" }
    val mine = list.indexOfFirst { it.getInt("id") == active }.coerceAtLeast(0)
    menu(act, list.mapIndexed { i, o ->
        val id = o.getInt("id")
        val out = id == active && !s.getBoolean("signed")
        Choice(if (out) R.drawable.ic_sign_out else if (id == active) R.drawable.ic_check else R.drawable.ic_person, name(i, o) + if (out) "  ·  sign in again" else "") {
            if (id != active) host.send(ev("switch_account").put("site", site).put("id", id))
            else if (out) host.send(ev("sign_in").put("site", site))
        }
    } + listOfNotNull(
        Choice(R.drawable.ic_add, if (MANY_ACCOUNTS) "Add another account" else "Sign in with another account") { host.send(ev("add_account").put("site", site)) },
        if (!s.getBoolean("signed")) null else Choice(R.drawable.ic_open, "Open my $label page") { host.send(ev("open_me").put("site", site)) },
        Choice(R.drawable.ic_sign_out, "Sign out ${name(mine, list[mine])}") { host.send(ev("remove_account").put("site", site).put("id", active)) },
    ))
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
        contentDescription = "Video${if (author.text.isEmpty()) "" else " by ${author.text}"}: ${v.optString("caption")}"
        Images.show(image, v.optString("poster"), dp(130))
    }
}

// -------------------------------------------------------------------- search

/** One search on all three sites, with the results in one grid. */
@android.annotation.SuppressLint("ViewConstructor")
class SearchScreen(private val act: Activity, private val host: Host, private val more: () -> Unit) : LinearLayout(act) {
    private val field = EditText(act)
    private val clear = act.icon(R.drawable.ic_close, 20, Palette.soft)
    private val tabs = act.row(gap = 0)
    private val note = act.row(gap = 0)
    private val body = FrameLayout(act)
    private val list = mutableListOf<JSONObject>()
    private var only = ""
    private var shownFor = ""
    private var view = JSONObject()
    private val grid = GridView(act).apply {
        numColumns = 3
        horizontalSpacing = dp(3); verticalSpacing = dp(3)
        isVerticalScrollBarEnabled = false
        selector = android.graphics.drawable.ColorDrawable(0x33FFFFFF)
    }
    private val adapter = object : BaseAdapter() {
        override fun getCount() = list.size
        override fun getItem(i: Int) = list[i]
        override fun getItemId(i: Int) = i.toLong()
        override fun getView(i: Int, old: View?, parent: ViewGroup): View = (old as? Tile ?: Tile(act)).apply { bind(list[i]) }
    }

    init {
        orientation = VERTICAL
        setBackgroundColor(Palette.bg)
        field.apply {
            hint = "Search TikTok, Instagram and YouTube"
            setTextColor(Palette.text); setHintTextColor(Palette.soft)
            textSize = 16f
            background = null
            setSingleLine()
            imeOptions = android.view.inputmethod.EditorInfo.IME_ACTION_SEARCH
            inputType = InputType.TYPE_CLASS_TEXT
            filters = arrayOf(InputFilter.LengthFilter(80))
            pad(0, 12)
            setOnEditorActionListener { _, _, _ -> search(text.toString()); true }
        }
        clear.pad(12, 12).size(44, 44).button("Clear", radius = 22) { search(""); field.requestFocus(); keyboard(true) }
        val box = act.row(act.icon(R.drawable.ic_search, 22, Palette.soft), field.fill(), clear, gap = 10).apply {
            setPadding(dp(14), 0, 0, 0)
            background = round(Palette.card, dp(12).toFloat())
        }
        addView(box, LayoutParams(MATCH, WRAP).apply { setMargins(dp(14), dp(10), dp(14), dp(10)) })
        addView(HorizontalScrollView(act).apply { isHorizontalScrollBarEnabled = false; addView(tabs) }, LayoutParams(MATCH, WRAP))
        addView(HorizontalScrollView(act).apply { isHorizontalScrollBarEnabled = false; addView(note) }, LayoutParams(MATCH, WRAP))
        addView(body, LayoutParams(MATCH, 0, 1f))
        grid.adapter = adapter
        grid.setOnItemClickListener { _, _, i, _ ->
            host.send(ev("play").put("site", list[i].getString("site")).put("url", list[i].getString("url"))); host.go("feed")
        }
        grid.setOnScrollListener(object : AbsListView.OnScrollListener {
            private var asked = 0
            override fun onScrollStateChanged(v: AbsListView, state: Int) {}
            override fun onScroll(v: AbsListView, first: Int, seen: Int, total: Int) {
                if (total < asked) asked = 0
                if (total > seen && first + seen >= total - 6 && total != asked) { asked = total; more() }
            }
        })
        update()
    }

    private fun keyboard(on: Boolean) {
        val m = act.getSystemService(Activity.INPUT_METHOD_SERVICE) as android.view.inputmethod.InputMethodManager
        if (on) m.showSoftInput(field, 0) else m.hideSoftInputFromWindow(windowToken, 0)
    }

    private fun search(words: String) {
        only = ""
        field.setText(words)
        if (words.isNotBlank()) { keyboard(false); field.clearFocus() }
        host.send(ev("search").put("words", words))
        update()
    }

    /** Draws the results that came in so far. */
    fun update() {
        view = host.view("search") as JSONObject
        val words = view.getString("words")
        if (!field.hasFocus()) field.setText(words)
        clear.visibility = if (words.isEmpty()) GONE else VISIBLE
        val all = view.getJSONArray("items").objects()
        val busy = view.getJSONArray("busy").let { a -> (0 until a.length()).map { a.getString(it) } }
        val none = view.getJSONArray("none").let { a -> (0 until a.length()).map { a.getString(it) } }

        tabs.removeAllViews()
        note.removeAllViews()
        if (words.isNotEmpty()) {
            tabs.setPadding(dp(14), 0, dp(6), dp(10))
            for ((site, name) in listOf("" to "All") + NAMES.toList()) {
                val n = if (site.isEmpty()) all.size else all.count { it.getString("site") == site }
                val sign = if (site.isNotEmpty() && site in busy) "…" else "$n"
                tabs.addView(act.pill("$name  $sign", site == only) { only = site; update() }, LayoutParams(WRAP, WRAP).apply { marginEnd = dp(8) })
            }
            // A page of its own for a name, and for a site that gave no list.
            val name = view.getString("name")
            fun open(text: String, action: () -> Unit) =
                note.addView(act.pill(text, false, action), LayoutParams(WRAP, WRAP).apply { marginEnd = dp(8) })
            if (name.isNotEmpty()) for ((site, label) in NAMES) if (only.isEmpty() || only == site)
                open("@$name on $label") { host.send(ev("open_author").put("site", site).put("name", name)) }
            for (site in none) if (only.isEmpty() || only == site)
                open("Search on ${NAMES[site]}") { host.send(ev("open_search").put("site", site)) }
        }
        note.setPadding(dp(14), 0, dp(6), if (note.childCount > 0) dp(10) else 0)

        val now = all.filter { only.isEmpty() || it.getString("site") == only }
        // Late results come in below the videos on screen, so nothing moves under the finger.
        val key = "$words/$only"
        val fixed = if (key == shownFor && grid.parent != null) list.take(grid.lastVisiblePosition + 1) else listOf()
        val urls = fixed.map { it.getString("url") }.toSet()
        val next = fixed + now.filter { it.getString("url") !in urls }
        if (key != shownFor || next.size != list.size) { list.clear(); list += next; adapter.notifyDataSetChanged() }
        shownFor = key
        val content = when {
            words.isEmpty() -> start()
            list.isNotEmpty() -> grid
            busy.any { only.isEmpty() || it == only } -> android.widget.ProgressBar(act).apply { indeterminateTintList = ColorStateList.valueOf(Palette.soft) }
            else -> act.label("No videos found for “$words”.", 15.5f, Palette.soft).apply { gravity = Gravity.CENTER; pad(40, 60) }
        }
        if (body.getChildAt(0) !== content) {
            body.removeAllViews()
            body.addView(content, if (content is android.widget.ProgressBar) frame(dp(36), dp(36), Gravity.CENTER) else frame(MATCH, MATCH))
        }
    }

    /** Before a search: the last ones, and the tags the user likes. */
    private fun start(): View = with(act) {
        val rows = column(gap = 0)
        fun item(icon: Int, s: String) = rows.addView(row(icon(icon, 22, Palette.soft), label(s, 16f).apply { maxLines = 1 }.fill(), gap = 14).apply { pad(2, 13); button(s, radius = 8) { search(s) } })
        fun head(s: String) = rows.addView(label(s, 17f, bold = true).apply { setPadding(0, dp(12), 0, dp(6)) })
        val recent = view.getJSONArray("recent")
        val tags = view.getJSONArray("tags")
        if (recent.length() > 0) {
            head("Recent")
            for (i in 0 until recent.length()) item(R.drawable.ic_history, recent.getString(i))
            rows.addView(pill("Clear recent searches", false) { host.send(ev("clear_searches")); update() }, LinearLayout.LayoutParams(WRAP, WRAP).apply { topMargin = dp(8) })
        }
        if (tags.length() > 0) {
            head("Tags you like")
            for (i in 0 until tags.length()) item(R.drawable.ic_search, tags.getString(i).removePrefix("#"))
        }
        if (rows.childCount == 0) rows.addView(label("Find videos and creators on all three sites at once. Type a name to open that creator’s page.", 15.5f, Palette.soft)
            .apply { gravity = Gravity.CENTER; pad(24, 60); setLineSpacing(dp(3).toFloat(), 1f) })
        scroll(this, rows)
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
    val dots = ArrayList<View>()
    fun draw() {
        avatar.set(name.text.toString(), color)
        dots.forEachIndexed { i, v -> v.alpha = if (i == color) 1f else 0.4f; v.isSelected = i == color }
    }
    val shown = if (first) Palette.FREE else Palette.AVATARS.size
    val colors = column(*(0 until shown).chunked(Palette.FREE).map { line ->
        row(*line.map { i ->
            val locked = i >= Palette.FREE && !host.shop.owned
            View(this).button("Colour ${i + 1}" + if (locked) ", for supporters" else "", Palette.AVATARS[i], 17) {
                if (locked) host.go("supporter") else { color = i; draw() }
            }.size(34, 34).also { dots += it }
        }.toTypedArray(), gap = 12)
    }.toTypedArray(), gap = 12)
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

/** The one thing for sale, in the Google Play build only. */
fun supporterScreen(act: Activity, host: Host): View = with(act) {
    val shop = host.shop
    fun gain(s: String) = row(icon(R.drawable.ic_check, 20, Palette.ACCENT), label(s, 15.5f).fill(), gap = 12)
    val buy = if (shop.owned) label("You are a supporter. Thank you!", 16f, bold = true)
    else pill("Become a supporter" + (shop.price?.let { "  ·  $it" } ?: ""), true) { shop.buy() }.apply { minHeight = dp(50) }
    scroll(act, column(
        row(back(host, "profile"), label("Doomscroll Supporter", 20f, bold = true), gap = 6),
        label("Doomscroll is free and has no ads of its own. If you like it, you can support the work on it once.", 16f, Palette.soft).apply { setLineSpacing(dp(3).toFloat(), 1f) },
        card(gain("Six more colours for your profile"), gain("A supporter badge next to your name"), gain("One payment, no subscription"), gap = 16),
        label("The feed, search, accounts and every other feature stay free for everyone. This purchase changes nothing on TikTok, Instagram or YouTube.", 13.5f, Palette.soft),
        buy, pill("Restore purchases", false) { shop.restore(true) }, gap = 18,
    ))
}

private fun Activity.back(host: Host, to: String) =
    icon(R.drawable.ic_back, 24, Palette.text).pad(10, 10).size(44, 44).button("Back", radius = 22) { host.go(to) }

/** Second step of the welcome: the three sites. */
fun connectScreen(act: Activity, host: Host): View = with(act) {
    val rows = column(gap = 0)
    // YouTube first: its Google account then also signs in to TikTok.
    for (s in (host.view("profile") as JSONObject).getJSONArray("sites").objects().sortedBy { "shorts tiktok reels".indexOf(it.getString("site")) }) {
        val site = s.getString("site")
        val how = when (site) {
            "shorts" -> "With your Google account"
            "tiktok" -> "With Google, the TikTok app or a password"
            else -> "With your Instagram name and password"
        }
        val dot = View(this).apply { background = round(Palette.site(site), dp(5).toFloat()); size(10, 10) }
        val action = when {
            s.getBoolean("signed") -> icon(R.drawable.ic_check, 24, 0xFF10B981.toInt())
            else -> pill("Connect", false) { host.send(ev("sign_in").put("site", site)) }
        }
        rows.addView(row(dot, column(label(s.getString("label"), 16f, bold = true), label(if (s.getBoolean("signed")) siteNote(s) else how, 13.5f, Palette.soft), gap = 4).fill(), action, gap = 12).apply { pad(0, 10) })
    }
    val content = column(
        label("Connect your accounts", 24f, bold = true),
        label("Start with YouTube: TikTok can then use the same Google account. You sign in on each site's own page, and Doomscroll never sees your password. Without an account most sites stop after a few videos.", 15.5f, Palette.soft).apply { setLineSpacing(dp(3).toFloat(), 1f) },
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
        addFlags(WindowManager.LayoutParams.FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS)
        @Suppress("DEPRECATION") run { statusBarColor = Color.TRANSPARENT; navigationBarColor = Color.TRANSPARENT }
        if (android.os.Build.VERSION.SDK_INT >= 29) isNavigationBarContrastEnforced = false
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
