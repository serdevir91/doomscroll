package com.erdevirlabs.doomscroll

import android.animation.Animator
import android.animation.AnimatorListenerAdapter
import android.animation.ValueAnimator
import android.annotation.SuppressLint
import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Color
import android.net.Uri
import android.os.Message
import android.os.SystemClock
import android.view.Gravity
import android.view.InputDevice
import android.view.MotionEvent
import android.view.View
import android.view.animation.DecelerateInterpolator
import android.view.animation.LinearInterpolator
import android.webkit.CookieManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import androidx.webkit.ProfileStore
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import org.json.JSONArray
import org.json.JSONObject
import org.json.JSONTokener
import kotlin.math.abs

val SITES = listOf("tiktok", "reels", "shorts")

/** Phones with a recent Android System WebView can keep several accounts per site. */
val MANY_ACCOUNTS by lazy { WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE) }

private val HOME = mapOf("tiktok" to "https://www.tiktok.com", "reels" to "https://www.instagram.com", "shorts" to "https://m.youtube.com")

/**
 * The pages of the sites, drawn by the system itself. A site can have several
 * ("shorts", "shorts:1"), so that several videos wait. Only the page in front is
 * visible; hidden pages use no drawing time.
 */
@SuppressLint("ViewConstructor")
class Pages(
    private val act: Activity,
    private val script: String,
    private val event: (JSONObject) -> Unit,
    private val crashed: () -> Unit,
) : FrameLayout(act) {
    private val web = HashMap<String, WebView>()
    private val stores = HashMap<String, String>()
    private val searches = HashMap<String, WebView>()
    private val shown = HashSet<String>()
    private val curtain = View(act).apply { setBackgroundColor(Color.BLACK); translationZ = 2f; visibility = GONE }
    private val ease = DecelerateInterpolator(1.6f)
    private var popup: WebView? = null
    private var popupBox: View? = null
    private var front: String? = null
    private var peek: String? = null
    private var from = 0
    private val polled = HashMap<String, Long>()
    private var dead = false
    var sliding = false; private set
    /** The user works on a site's own page, so the site may open a sign-in window. */
    var siteOpen = false
        set(on) { field = on; if (!on) closePopup() }

    init {
        addView(curtain, LayoutParams(MATCH, MATCH))
    }

    private open inner class Client(val site: String) : WebViewClient() {
        override fun shouldOverrideUrlLoading(v: WebView, r: WebResourceRequest): Boolean {
            val url = r.url.toString()
            if (Native.mayOpen(url)) return false
            event(JSONObject().put("t", "link").put("site", site).put("url", url))
            return true
        }
        // All pages share one process, so all of them are gone, and each one reports it.
        override fun onRenderProcessGone(v: WebView, d: RenderProcessGoneDetail): Boolean {
            if (!dead) { dead = true; crashed() }
            return true
        }
    }

    private open inner class Chrome(val site: String) : WebChromeClient() {
        // Without it Android draws a big grey play sign over each new video.
        override fun getDefaultVideoPoster(): Bitmap = Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888)
        // "Continue with Google" and the like open a window and report to the page that
        // opened it. In the same view that page would be gone and the sign-in could not end.
        override fun onCreateWindow(v: WebView, dialog: Boolean, gesture: Boolean, result: Message): Boolean {
            if (!siteOpen) return false
            (result.obj as WebView.WebViewTransport).webView = openPopup(site)
            result.sendToTarget()
            return true
        }
        override fun onCloseWindow(v: WebView) { if (v === popup) closePopup() }
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun view(site: String, store: String?) = WebView(act).apply {
        // Has to be the first call on a new view.
        if (store != null && MANY_ACCOUNTS) WebViewCompat.setProfile(this, store)
        setBackgroundColor(Color.BLACK)
        isVerticalScrollBarEnabled = false
        overScrollMode = OVER_SCROLL_NEVER
        settings.javaScriptEnabled = true
        settings.domStorageEnabled = true
        settings.mediaPlaybackRequiresUserGesture = false
        settings.allowFileAccess = false
        settings.allowContentAccess = false
        settings.setSupportMultipleWindows(true)
        settings.javaScriptCanOpenWindowsAutomatically = true
        webChromeClient = Chrome(site)
    }

    private fun page(id: String) = view(site(id), stores[site(id)]).apply {
        visibility = INVISIBLE
        webViewClient = object : Client(site(id)) {
            override fun onPageStarted(v: WebView, url: String, icon: Bitmap?) = inject(v)
            override fun onPageFinished(v: WebView, url: String) { inject(v); accounts() }
            override fun doUpdateVisitedHistory(v: WebView, url: String, reload: Boolean) =
                event(JSONObject().put("t", "url").put("page", id).put("url", url))
        }
    }

    private fun inject(v: WebView) {
        val id = web.entries.firstOrNull { it.value === v }?.key ?: return
        v.evaluateJavascript(script) { event(JSONObject().put("t", "injected").put("page", id)) }
    }

    private fun site(id: String) = id.substringBefore(':')

    /** Pages open with their first address. */
    private fun open(id: String) = web.getOrPut(id) { page(id).also { addView(it, 0, LayoutParams(MATCH, MATCH)) } }

    fun close(id: String) {
        val old = web.remove(id) ?: return
        shown -= id
        polled -= id
        if (front == id) front = null
        if (peek == id) peek = null
        removeView(old)
        // Later, because this can run inside a call of the old view.
        post { old.destroy() }
    }

    // ---------------------------------------------------------------- accounts

    private fun jar(store: String?): CookieManager =
        if (store == null || !MANY_ACCOUNTS) CookieManager.getInstance()
        else ProfileStore.getInstance().getOrCreateProfile(store).cookieManager

    /** Looks only whether a site's session cookie exists. */
    fun accounts() {
        fun has(site: String, name: String) = jar(stores[site]).getCookie(HOME.getValue(site))?.split(';')
            ?.any { it.trim().startsWith("$name=") && it.trim().length > name.length + 1 } == true
        event(JSONObject().put("t", "accounts").put("signed", JSONObject()
            .put("tiktok", has("tiktok", "sessionid"))
            .put("reels", has("reels", "sessionid"))
            .put("shorts", has("shorts", "LOGIN_INFO"))))
    }

    /** A cookie store belongs to a view for life, so another account needs a new view. */
    fun account(site: String, store: String?) {
        if (stores[site] == store) return
        if (store == null) stores -= site else stores[site] = store
        // It opens again, in front if it was there, with the next address.
        val old = web.remove(site) ?: return
        val new = open(site)
        new.visibility = old.visibility
        new.translationY = old.translationY
        new.translationZ = old.translationZ
        removeView(old)
        // Later, because this can run inside a call of the old view.
        post { old.destroy() }
    }

    /** Signs out one account. */
    fun forget(site: String, store: String?) {
        if (store != null && MANY_ACCOUNTS) {
            // Android deletes a store only at the next start, see [clean].
            ProfileStore.getInstance().getOrCreateProfile(store).let { it.cookieManager.removeAllCookies(null); it.webStorage.deleteAllData() }
            return
        }
        val jar = jar(null)
        val urls = listOf(HOME.getValue(site)) +
            if (site == "shorts") listOf("https://www.youtube.com", "https://accounts.google.com", "https://www.google.com") else listOf()
        for (url in urls) {
            val host = Uri.parse(url).host!!
            for (name in jar.getCookie(url).orEmpty().split(';').map { it.substringBefore('=').trim() }.filter { it.isNotEmpty() }) {
                val end = "$name=; Max-Age=0; Path=/; Secure"
                jar.setCookie(url, end)
                jar.setCookie(url, "$end; Domain=.$host")
                jar.setCookie(url, "$end; Domain=.${host.substringAfter('.')}")
            }
            WebStorage.getInstance().deleteOrigin(url)
        }
        jar.flush()
    }

    /** Deletes the cookie stores of accounts that are gone. */
    fun clean(names: JSONArray) {
        if (!MANY_ACCOUNTS) return
        val used = (0 until names.length()).map { names.getString(it) }
        val all = ProfileStore.getInstance()
        for (n in all.allProfileNames) if (n !in used && SITES.any { n.startsWith("$it-") }) runCatching { all.deleteProfile(n) }
    }

    fun signOut(done: () -> Unit) {
        if (MANY_ACCOUNTS) ProfileStore.getInstance().let { all ->
            for (n in all.allProfileNames) all.getProfile(n)?.let { it.cookieManager.removeAllCookies(null); it.webStorage.deleteAllData() }
        }
        WebStorage.getInstance().deleteAllData()
        CookieManager.getInstance().removeAllCookies { flush(); done() }
    }

    /** Otherwise a sign-in can be lost when the app is closed soon after it. */
    fun flush() {
        for (s in listOf(null) + stores.values.distinct()) jar(s).flush()
    }

    // ------------------------------------------------------------ sign-in window

    private fun openPopup(site: String): WebView {
        closePopup()
        val address = TextView(act).apply { setTextColor(Color.WHITE); textSize = 15f; maxLines = 1; ellipsize = android.text.TextUtils.TruncateAt.END }
        val view = view(site, stores[site]).apply {
            webViewClient = object : Client(site) {
                override fun onPageStarted(v: WebView, url: String, icon: Bitmap?) { address.text = Uri.parse(url).host }
            }
        }
        val bar = act.row(address.fill(), act.pill("Close", false) { closePopup() }.apply { setTextColor(Color.WHITE); background.alpha = 255 }, gap = 12)
            .apply { setPadding(dp(16), 0, dp(8), 0); setBackgroundColor(0xFF1B1B21.toInt()) }
        val box = LinearLayout(act).apply {
            orientation = LinearLayout.VERTICAL
            translationZ = 3f
            isClickable = true
            addView(bar, LinearLayout.LayoutParams(MATCH, dp(52)))
            addView(view, LinearLayout.LayoutParams(MATCH, 0, 1f))
        }
        addView(box, LayoutParams(MATCH, MATCH, Gravity.TOP))
        popup = view
        popupBox = box
        return view
    }

    fun closePopup(): Boolean {
        val view = popup ?: return false
        popup = null
        removeView(popupBox)
        popupBox = null
        // Not inside a call of the view itself.
        post { view.destroy() }
        accounts()
        return true
    }

    /** Back button inside the sign-in window. */
    fun popupBack(): Boolean = popup?.let { if (it.canGoBack()) it.goBack() else closePopup(); true } ?: false

    // ---------------------------------------------------------------- comments

    /** A page of the same account for the sheet over the video; `done` when the site goes back to the video. */
    fun sheet(site: String, url: String, done: () -> Unit) = view(site, stores[site]).apply {
        var arrived = false
        webViewClient = object : Client(site) {
            override fun doUpdateVisitedHistory(v: WebView, url: String, reload: Boolean) {
                val path = Uri.parse(url).path.orEmpty()
                if (path.endsWith("/comments/")) arrived = true
                else if (arrived && Regex("/(p|reels?)/[^/]+/?").matches(path)) done()
            }
        }
        loadUrl(url)
    }

    // ------------------------------------------------------------------ search

    /** The search runs on pages of its own, so the feed keeps its place. */
    fun search(site: String, url: String) {
        val view = searches.getOrPut(site) {
            view(site, stores[site]).apply {
                webViewClient = object : Client(site) {
                    override fun onPageFinished(v: WebView, url: String) = v.evaluateJavascript(script, null)
                }
                settings.blockNetworkImage = false
                this@Pages.addView(this, 0, LayoutParams(MATCH, MATCH))
            }
        }
        view.loadUrl(url)
    }

    fun more() { for (w in searches.values) w.evaluateJavascript("window.__ds&&__ds.more()", null) }

    fun endSearch() {
        for (w in searches.values) { removeView(w); w.destroy() }
        searches.clear()
    }

    // ------------------------------------------------------------------- pages

    /** Asks the pages for their state: the one in front often, idle ones rarely. */
    fun poll(now: Long) {
        // While pages slide every moment belongs to the drawing.
        if (dead || sliding || dragging) return
        for ((s, w) in web.toList()) {
            val every = if (s == front) 250 else if (s in shown) 300 else 3000
            if (now - (polled[s] ?: 0) < every) continue
            polled[s] = now
            // An empty state tells the core that the page is something else, such as a sign-in page.
            w.evaluateJavascript("window.__ds?__ds.state():'{}'") { raw ->
                val json = text(raw) ?: return@evaluateJavascript
                if (web[s] === w) event(JSONObject().put("t", "page").put("page", s).put("state", JSONObject(json)))
            }
        }
        if (siteOpen && now - (polled["accounts"] ?: 0) > 1000) { polled["accounts"] = now; accounts() }
        if (searches.isEmpty() || now - (polled["search"] ?: 0) < 600) return
        polled["search"] = now
        for ((s, w) in searches) w.evaluateJavascript("window.__ds?__ds.results():'[]'") { raw ->
            val json = text(raw) ?: return@evaluateJavascript
            if (json != "[]" && searches[s] === w) event(JSONObject().put("t", "found").put("site", s).put("items", JSONArray(json)))
        }
    }

    private fun text(raw: String) = runCatching { JSONTokener(raw).nextValue() as? String }.getOrNull()

    fun load(s: String, url: String) = open(s).loadUrl(url)
    fun eval(s: String, js: String) { web[s]?.evaluateJavascript("window.__ds&&__ds.$js", null) }
    fun page() = front?.let { web[it] }

    fun show(s: String, on: Boolean) {
        val w = web[s] ?: return
        if (on) shown += s else shown -= s
        w.visibility = if (on) VISIBLE else INVISIBLE
        if (!sliding && !dragging) park(s)
    }

    /**
     * A page behind the front one would be drawn in full with every frame. One line at
     * the bottom edge keeps it alive and ready at almost no cost.
     */
    private fun park(s: String) {
        val w = web[s] ?: return
        w.translationY = if (s == front || height == 0) 0f else height - 1f
        w.translationZ = if (s == front) 1f else 0f
    }

    override fun onSizeChanged(w: Int, h: Int, ow: Int, oh: Int) {
        super.onSizeChanged(w, h, ow, oh)
        if (!sliding) web.keys.forEach(::park)
    }

    // ---------------------------------------------------------------- movement

    var dragging = false; private set
    /** The next video is on the page in front, so the site itself follows the finger. */
    var inside = false; private set
    private val finger = Finger()

    fun peek(s: String?, inside: Boolean) {
        dragging = true
        this.inside = inside
        peek = s
        s?.let { web[it]?.apply { animate().cancel(); translationY = this@Pages.height.toFloat(); translationZ = 1f; visibility = VISIBLE } }
    }

    fun hold(x: Float, y: Float) { if (inside) page()?.let { finger.down(it, x, y) } }

    fun drag(dy: Float) {
        if (inside) return finger.move(dy)
        front?.let { web[it]?.translationY = dy }
        peek?.let { web[it]?.translationY = dy + height }
    }

    fun release() {
        val h = height.toFloat()
        val p = peek
        dragging = false
        if (inside) return finger.back()
        front?.let { slide(it, 0f) {} }
        p?.let { s ->
            slide(s, h) {
                if (s != front && s !in shown) web[s]?.visibility = INVISIBLE
                if (s != front) park(s)
            }
        }
        peek = null
    }

    private fun slide(s: String, to: Float, end: () -> Unit) {
        val w = web[s] ?: return end()
        w.animate().translationY(to).setDuration(230).setInterpolator(ease).withEndAction(end).start()
    }

    /** Brings [s] to the front; [end] runs when the slide is over. */
    fun front(s: String, via: String, end: () -> Unit) {
        val old = front
        val h = height.toFloat()
        val view = open(s)
        front = s
        peek = null
        dragging = false
        web.values.forEach { it.animate().cancel() }
        view.visibility = VISIBLE
        val over = {
            sliding = false
            web.keys.forEach(::park)
            end()
        }
        when (via) {
            "up" -> {
                sliding = true
                if (view.translationY == 0f) view.translationY = h
                view.translationZ = 1f
                old?.let { slide(it, -h) {} }
                slide(s, 0f, over)
            }
            // The site scrolls to the video itself; only the way of the finger is left.
            "roll" -> {
                sliding = true
                finger.fling()
                slide(s, 0f, over)
            }
            "wait_down" -> {
                sliding = true
                from = -1
                (web[old] ?: view).animate().translationY(h).setDuration(200).setInterpolator(ease).withEndAction {
                    curtain.visibility = VISIBLE
                    over()
                }.start()
            }
            else -> { curtain.visibility = GONE; over() }
        }
    }

    fun cover() { from = 0; curtain.visibility = VISIBLE }

    fun reveal() {
        if (curtain.visibility != VISIBLE) return
        curtain.visibility = GONE
        front?.let { web[it]?.translationY = from * height.toFloat(); slide(it, 0f) {} }
    }

    /** Passes the swipe on to the site in front and gives it a clean end. */
    private inner class Finger {
        private var view: WebView? = null
        private var x = 0f
        private var y = 0f
        private var dy = 0f
        private var since = 0L
        private var end: ValueAnimator? = null

        private fun send(action: Int) {
            val v = view ?: return
            val e = MotionEvent.obtain(since, SystemClock.uptimeMillis(), action, x, y + dy, 0)
            e.source = InputDevice.SOURCE_TOUCHSCREEN
            v.dispatchTouchEvent(e)
            e.recycle()
        }

        fun down(v: WebView, x: Float, y: Float) {
            end?.end()
            view = v
            // The sites have their buttons on the right.
            this.x = x.coerceAtMost(width * 0.6f)
            this.y = y
            dy = 0f
            since = SystemClock.uptimeMillis()
            send(MotionEvent.ACTION_DOWN)
        }

        fun move(to: Float) {
            dy = to
            send(MotionEvent.ACTION_MOVE)
        }

        private fun finish(to: Float, time: Long, last: Int) {
            if (view == null) return
            end = ValueAnimator.ofFloat(dy, to).apply {
                duration = time
                interpolator = LinearInterpolator()
                addUpdateListener { move(it.animatedValue as Float) }
                addListener(object : AnimatorListenerAdapter() {
                    override fun onAnimationEnd(a: Animator) { send(last); view = null }
                })
                start()
            }
        }

        /** Sites go on for sure only when the finger passes the middle, so every swipe that counts does. */
        fun fling() {
            val way = if (dy < 0) -1 else 1
            finish(way * maxOf(height * 0.56f, abs(dy) + height * 0.05f), 110, MotionEvent.ACTION_UP)
        }

        fun back() = finish(0f, 160, MotionEvent.ACTION_CANCEL)
    }

    fun destroy() {
        closePopup()
        endSearch()
        for (w in web.values) { removeView(w); w.destroy() }
        web.clear()
    }
}
