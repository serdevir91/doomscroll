package com.erdevirlabs.doomscroll

import android.app.Activity
import android.app.ActivityManager
import android.content.Intent
import android.graphics.Color
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.webkit.WebView
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import org.json.JSONArray
import org.json.JSONObject
import java.util.TimeZone

/**
 * Draws what the Rust core decides. Every touch and page report goes to
 * [Native.send]; the answer holds commands for the pages and the screen state.
 */
class MainActivity : Activity(), Host {
    private val handler = Handler(Looper.getMainLooper())
    private lateinit var script: String
    private lateinit var root: FrameLayout
    private lateinit var pages: Pages
    private lateinit var feed: Feed
    private lateinit var screen: FrameLayout
    private lateinit var nav: LinearLayout
    private lateinit var siteBar: LinearLayout
    private lateinit var empty: LinearLayout
    private lateinit var emptyText: TextView
    private lateinit var emptyButton: TextView
    private lateinit var notice: Notice
    private lateinit var updater: Updater
    override lateinit var shop: Shop
    private lateinit var siteName: TextView
    private lateinit var siteAccounts: View
    private lateinit var me: Initial

    private var ui = JSONObject()
    private var at = "feed"
    private var mode = ""
    private var top = 0
    private var bottom = 0
    private var resumed = false
    private var drawnSites = ""
    private var sheet: LinearLayout? = null
    private var sheetWeb: WebView? = null
    private var drawnSearch = 0L
    private var touching = false

    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        WebView.setWebContentsDebuggingEnabled(BuildConfig.DEBUG)
        script = Native.open(filesDir.path)
        updater = Updater(this) { notice.show(it) }
        shop = Shop(this, { notice.show(it) }) { if (at in listOf("profile", "supporter")) redraw() }
        if (Build.VERSION.SDK_INT >= 30) window.setDecorFitsSystemWindows(false)
        else @Suppress("DEPRECATION") {
            window.decorView.systemUiVisibility =
                View.SYSTEM_UI_FLAG_LAYOUT_STABLE or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION
        }
        if (Build.VERSION.SDK_INT >= 29) window.isNavigationBarContrastEnforced = false
        // Without this the display jumps between 30 and 60 Hz several times per second, which stutters.
        if (Build.VERSION.SDK_INT >= 35) window.isFrameRatePowerSavingsBalanced = false
        ui = reply(ev("tick"))
        Palette.apply(this, ui.optString("theme"))
        build()
        room = memory()
        send(start())
        if (!ui.optBoolean("ready")) go("welcome")
        updater.check(false)
    }

    private fun start() = ev("start").put("many", MANY_ACCOUNTS).put("pages", room)

    /** Every page keeps a video ready, but costs memory; after a crash fewer pages open. */
    private var room = 0

    private fun memory(): Int {
        val m = ActivityManager.MemoryInfo().also { getSystemService(ActivityManager::class.java).getMemoryInfo(it) }
        val gb = m.totalMem / 1e9
        return if (m.lowMemory || gb < 4) 3 else if (gb < 6.5) 4 else 6
    }


    private fun build() {
        pages = Pages(this, script, { send(it) }) {
            // The page process died; start it again.
            if (resumed) room = 3
            handler.post { closeSheet(); pages.destroy(); mode = ""; build(); send(start()); go(at) }
        }
        feed = Feed(this, pages, { send(it) }, ::more)
        screen = FrameLayout(this).apply { visibility = View.GONE; isClickable = true }
        nav = LinearLayout(this)
        siteName = label("", 15.5f, Color.WHITE, true)
        me = Initial(this)
        siteAccounts = pill("Accounts", false) { accounts(this, this, ui.optString("site")) }.apply { setTextColor(Color.WHITE) }
        siteBar = row(siteName.fill(), siteAccounts, pill("Back to feed", true) { send(ev("close_site")) }, gap = 8).apply {
            setBackgroundColor(Color.BLACK); setPadding(dp(16), 0, dp(8), 0); visibility = View.GONE
        }
        emptyText = label("", 15f, 0xFFB0B0BA.toInt())
        emptyButton = pill("Connect a site", true) { asking()?.let { send(ev("open_site").put("site", it)) } ?: go("profile") }
        empty = column(
            label("Nothing to play yet", 20f, Color.WHITE, true), emptyText, emptyButton, pill("Try again", false) { send(ev("signed_out")) }, gap = 14,
        ).apply { pad(32, 0); visibility = View.GONE }
        notice = Notice(this)
        // The window itself is black; another black layer would only cost drawing time.
        root = FrameLayout(this).apply {
            addView(pages, frame(MATCH, MATCH))
            addView(feed, frame(MATCH, MATCH))
            addView(empty, frame(MATCH, WRAP, Gravity.CENTER))
            addView(screen, frame(MATCH, MATCH))
            addView(nav, frame(MATCH, WRAP, Gravity.BOTTOM))
            addView(siteBar, frame(MATCH, dp(BAR), Gravity.BOTTOM))
            addView(notice, frame(WRAP, WRAP, Gravity.TOP or Gravity.CENTER_HORIZONTAL))
            setOnApplyWindowInsetsListener { _, i -> insets(i); i }
        }
        setContentView(root)
        drawNav()
        root.requestApplyInsets()
    }

    /** A site that waits for the user's answer. */
    private fun asking() = ui.optJSONObject("sites")?.let { s -> NAMES.keys.firstOrNull { s.optString(it) == "ask" } }

    private fun insets(i: WindowInsets) {
        if (Build.VERSION.SDK_INT >= 30) {
            val bars = i.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            top = bars.top
            bottom = maxOf(bars.bottom, i.getInsets(WindowInsets.Type.ime()).bottom)
        } else @Suppress("DEPRECATION") { top = i.systemWindowInsetTop; bottom = i.systemWindowInsetBottom }
        layout()
    }

    /** The pages keep their size in the feed; only a site's own view makes room for its bar. */
    private fun layout() {
        val site = mode == "site"
        fun View.margins(t: Int, b: Int) {
            val p = layoutParams as FrameLayout.LayoutParams
            if (p.topMargin != t || p.bottomMargin != b) { p.topMargin = t; p.bottomMargin = b; layoutParams = p }
        }
        sheet?.let {
            // The keyboard moves only the comments, not the video behind them.
            it.margins(top, bottom)
            return
        }
        pages.margins(if (site) top else 0, if (site) bottom + dp(BAR) else bottom)
        feed.margins(0, bottom + dp(BAR))
        feed.insets(top)
        screen.setPadding(0, top, 0, if (nav.visibility == View.VISIBLE) bottom + dp(BAR) else bottom)
        nav.setPadding(0, 0, 0, bottom)
        siteBar.margins(0, bottom)
        notice.margins(top + dp(10), 0)
    }

    // -------------------------------------------------------------------- core

    private fun reply(e: JSONObject) = JSONObject(Native.send(e.toString())).let { it.optJSONObject("ui") ?: ui }

    override fun send(e: JSONObject): JSONObject {
        val out = JSONObject(Native.send(e.toString()))
        out.optJSONArray("cmds")?.let { for (i in 0 until it.length()) run(it.getJSONObject(i)) }
        out.optJSONObject("ui")?.let { ui = it; render() }
        return out
    }

    override fun view(what: String): Any = JSONObject(Native.send(ev("view").put("what", what).toString())).let {
        it.optJSONObject("view") ?: it.optJSONArray("view") ?: JSONArray()
    }

    private fun run(c: JSONObject) {
        val site = c.optString("site")
        val page = c.optString("page")
        when (c.getString("c")) {
            "load" -> pages.load(page, c.getString("url"))
            "close" -> pages.close(page)
            "eval" -> pages.eval(page, c.getString("js"))
            "show" -> pages.show(page, c.getBoolean("on"))
            "peek" -> pages.peek(if (c.isNull("page")) null else page, c.getBoolean("inside"))
            "front" -> {
                if (c.getString("via") != "cut") feed.leave()
                // Later, because the core is still busy with this event.
                pages.front(page, c.getString("via")) { handler.post { send(ev("settled")) } }
            }
            "reveal" -> pages.reveal()
            "cover" -> pages.cover()
            "account" -> pages.account(site, store(c))
            "forget" -> pages.forget(site, store(c))
            "stores" -> pages.clean(c.getJSONArray("names"))
            "sheet" -> openSheet(site, c.getString("url"))
            "open_app" -> openApp(c.getString("url"), c.getJSONArray("apps"))
            "search" -> pages.search(site, c.getString("url"))
            "search_end" -> pages.endSearch()
            "keep" -> Images.keep(this, c.getString("url"))
            "notice" -> notice.show(c.getString("text"))
            "share" -> startActivity(Intent.createChooser(
                Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, c.getString("text")), null))
        }
    }

    private fun store(c: JSONObject) = if (c.isNull("store")) null else c.getString("store")

    /** The comments, over the lower part of the video that plays on. */
    private fun openSheet(site: String, url: String) {
        closeSheet()
        val web = pages.sheet(site, url) { closeSheet() }
        val bar = row(label("Comments", 16f, Color.WHITE, true).fill(),
            icon(R.drawable.ic_close, 22, Color.WHITE).pad(11, 11).size(44, 44).button("Close comments", radius = 22) { closeSheet() }).apply {
            setPadding(dp(16), dp(4), dp(6), dp(4))
        }
        val box = column(bar, web.apply { layoutParams = LinearLayout.LayoutParams(MATCH, 0, 1f) }).apply {
            background = GradientDrawable().apply {
                setColor(0xFF16161B.toInt()); val r = dp(16).toFloat(); cornerRadii = floatArrayOf(r, r, r, r, 0f, 0f, 0f, 0f)
            }
            isClickable = true
        }
        sheetWeb = web
        sheet = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            addView(View(this@MainActivity).apply { contentDescription = "Close comments"; setOnClickListener { closeSheet() } },
                LinearLayout.LayoutParams(MATCH, 0, 3f))
            addView(box, LinearLayout.LayoutParams(MATCH, 0, 7f))
        }
        root.addView(sheet, root.indexOfChild(notice), frame(MATCH, MATCH))
        layout()
        box.translationY = root.height * 0.7f
        box.animate().translationY(0f).setDuration(220).start()
        cover()
    }

    private fun closeSheet(): Boolean {
        val old = sheet ?: return false
        val web = sheetWeb
        sheet = null
        sheetWeb = null
        hideKeyboard()
        root.removeView(old)
        // Later, because this can run inside a call of the page.
        handler.post { web?.destroy() }
        cover()
        layout()
        return true
    }

    /** Hands the sign-in link to the site's own app; the page waits for its answer. */
    private fun openApp(url: String, apps: JSONArray) {
        for (i in 0 until apps.length()) {
            val open = Intent(Intent.ACTION_VIEW, Uri.parse(url)).setPackage(apps.getString(i))
            if (runCatching { startActivity(open) }.isSuccess) return
        }
        notice.show("The TikTok app is not on this phone. Use another way to sign in.")
    }

    private fun render() {
        val m = ui.optString("mode")
        feed.canGoBack = ui.optBoolean("back")
        feed.render(ui)
        val sites = ui.optJSONObject("sites").toString()
        if (sites != drawnSites && at in listOf("profile", "connect") && !touching) redraw()
        val found = ui.optLong("search")
        if (found != drawnSearch && at == "search") { drawnSearch = found; (screen.getChildAt(0) as? SearchScreen)?.update() }
        siteAccounts.visibility = if (ui.optBoolean("signed")) View.VISIBLE else View.GONE
        if (m == "empty") {
            val s = asking()
            emptyText.text = if (s == null) "Check your connection, or connect a site so it can show your feed."
                else "${NAMES[s]} asks you something first, for example about cookies."
            emptyButton.text = if (s == null) "Connect a site" else "Answer ${NAMES[s]}"
        }
        if (m == mode) return
        val was = mode
        mode = m
        val site = m == "site"
        pages.siteOpen = site
        siteName.text = ui.optString("label")
        siteBar.visibility = if (site) View.VISIBLE else View.GONE
        feed.visibility = if (site) View.GONE else View.VISIBLE
        empty.visibility = if (m == "empty") View.VISIBLE else View.GONE
        if (site) hideKeyboard() else if (was == "site") pages.flush()
        // After a visit to a site the user returns to the screen they came from.
        cover()
        if (was == "site" && at != "feed") go(at)
        drawNav()
        layout()
    }

    // ----------------------------------------------------------------- screens

    /** Shows new site states without moving the page under the user's finger. */
    private fun redraw() {
        val y = screen.getChildAt(0)?.scrollY ?: 0
        go(at)
        screen.getChildAt(0)?.let { v -> v.post { v.scrollY = y } }
    }

    override fun go(screen: String) {
        val to = if (screen == "feed" && !ui.optBoolean("ready")) "connect" else screen
        val before = at
        at = to
        hideKeyboard()
        closeSheet()
        // The results stay; only the pages behind them close.
        if (before == "search" && to != "search") send(ev("search_end"))
        Palette.apply(this, ui.optString("theme"))
        drawnSites = ui.optJSONObject("sites").toString()
        this.screen.removeAllViews()
        if (to != "feed") {
            this.screen.setBackgroundColor(Palette.bg)
            this.screen.addView(when {
                to == "welcome" -> editScreen(this, this, true)
                to == "connect" -> connectScreen(this, this)
                to == "search" -> SearchScreen(this, this) { pages.more() }
                to == "edit" -> editScreen(this, this, false)
                to == "supporter" -> supporterScreen(this, this)
                to.startsWith("library:") -> libraryScreen(this, this, to.substringAfter(':'))
                else -> profileScreen(this, this)
            }, frame(MATCH, MATCH))
        }
        cover()
        if ((before == "feed") != (to == "feed")) playing()
        if (to == "profile") review()
        drawNav()
        layout()
    }

    /** Asks for a review once, when the user looks at a profile that already has some history. */
    private fun review() {
        val once = getSharedPreferences("review", MODE_PRIVATE)
        if (!shop.open || once.getBoolean("asked", false) || (view("profile") as JSONObject).optLong("videos") < 100) return
        once.edit().putBoolean("asked", true).apply()
        shop.rate(false)
    }

    private fun cover() {
        val on = at != "feed" && mode != "site"
        screen.visibility = if (on) View.VISIBLE else View.GONE
        // Screen readers must not find the feed behind a screen, nor the sites' hidden buttons.
        fun access(v: View, yes: Boolean) {
            v.importantForAccessibility =
                if (yes) View.IMPORTANT_FOR_ACCESSIBILITY_AUTO else View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        }
        access(pages, mode == "site")
        access(feed, !on && sheet == null)
    }

    /** The video plays only while the feed is on screen. */
    private fun playing() {
        val on = resumed && (at == "feed" || mode == "site")
        send(ev("foreground").put("on", on).put("offset", TimeZone.getDefault().getOffset(System.currentTimeMillis()) / 60_000))
    }

    private fun drawNav() {
        nav.removeAllViews()
        nav.visibility = if (mode == "site" || at in listOf("welcome", "connect", "edit", "supporter")) View.GONE else View.VISIBLE
        val black = at == "feed"
        nav.setBackgroundColor(if (black) Color.BLACK else Palette.bg)
        val on = if (black) Color.WHITE else Palette.text
        val off = if (black) 0xFF9A9AA5.toInt() else Palette.soft
        fun tab(name: String, to: String, icon: View, here: Boolean) {
            val v = row(icon).apply {
                gravity = Gravity.CENTER
                isSelected = here
                button(name, radius = 12) { if (here && to == "feed") Unit else go(to) }
            }
            nav.addView(v, LinearLayout.LayoutParams(0, dp(BAR), 1f))
        }
        fun tab(name: String, to: String, plain: Int, filled: Int, here: Boolean) =
            tab(name, to, icon(if (here) filled else plain, 27, if (here) on else off), here)
        tab("Feed", "feed", R.drawable.ic_home, R.drawable.ic_home_on, black)
        tab("Search", "search", R.drawable.ic_search, R.drawable.ic_search_on, at == "search")
        tab("Library", "library:liked", R.drawable.ic_library, R.drawable.ic_library_on, at.startsWith("library"))
        me.set(ui.optString("name"), ui.optInt("color"))
        me.ring(if (at == "profile") on else 0)
        (me.parent as? LinearLayout)?.removeView(me)
        tab("Profile", "profile", me.size(28, 28), at == "profile")
        lightBars(!black && !Palette.dark && mode != "site")
    }

    private fun lightBars(on: Boolean) {
        if (Build.VERSION.SDK_INT >= 30) {
            val mask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
            window.insetsController?.setSystemBarsAppearance(if (on) mask else 0, mask)
        } else @Suppress("DEPRECATION") {
            val mask = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR or View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
            val v = window.decorView
            v.systemUiVisibility = if (on) v.systemUiVisibility or mask else v.systemUiVisibility and mask.inv()
        }
    }

    private fun more() {
        if (mode != "feed") return
        val site = ui.optString("site")
        val label = ui.optString("label")
        menu(this, listOfNotNull(
            Choice(R.drawable.ic_less, "Show less like this") { send(ev("dislike")) },
            Choice(R.drawable.ic_open, "Open on $label") { send(ev("open_site").put("site", site)) },
            Choice(R.drawable.ic_settings, "Change your mix") { go("profile") },
        ))
    }

    override fun dispatchTouchEvent(e: MotionEvent): Boolean {
        touching = e.actionMasked != MotionEvent.ACTION_UP && e.actionMasked != MotionEvent.ACTION_CANCEL
        return super.dispatchTouchEvent(e)
    }

    private fun hideKeyboard() {
        currentFocus?.let {
            (getSystemService(INPUT_METHOD_SERVICE) as android.view.inputmethod.InputMethodManager).hideSoftInputFromWindow(it.windowToken, 0)
        }
    }

    override fun checkUpdate() = updater.check(true)
    override fun openLink(url: String) { runCatching { startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) } }
    override fun signOut() = pages.signOut { send(ev("signed_out")); pages.accounts(); go("profile"); notice.show("Signed out of all sites.") }

    // --------------------------------------------------------------- lifecycle

    private val loop = object : Runnable {
        override fun run() {
            pages.poll(SystemClock.uptimeMillis())
            if (!pages.sliding && !pages.dragging) send(ev("tick"))
            handler.postDelayed(this, 250)
        }
    }

    override fun onResume() {
        super.onResume()
        resumed = true
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        playing()
        handler.post(loop)
        updater.onResume()
    }

    override fun onPause() {
        super.onPause()
        pages.flush()
        resumed = false
        handler.removeCallbacks(loop)
        playing()
    }

    override fun onDestroy() {
        closeSheet()
        super.onDestroy()
        updater.close()
        shop.close()
        pages.destroy()
    }

    override fun onNewIntent(i: Intent) {
        super.onNewIntent(i)
        updater.onIntent(i)
    }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        when {
            sheet != null -> sheetWeb?.takeIf { it.canGoBack() }?.goBack() ?: closeSheet()
            pages.popupBack() -> Unit
            mode == "site" -> pages.page()?.let { if (it.canGoBack() && !ui.optString("key").isNotEmpty()) it.goBack() else send(ev("close_site")) }
            at == "connect" && !ui.optBoolean("ready") -> go("welcome")
            at == "edit" || at == "supporter" -> go("profile")
            at != "feed" && at != "welcome" -> go("feed")
            else -> moveTaskToBack(true)
        }
    }

    private companion object { const val BAR = 48 }
}
