package com.erdevirlabs.doomscroll

import android.annotation.SuppressLint
import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Color
import android.view.View
import android.view.animation.DecelerateInterpolator
import android.webkit.CookieManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import org.json.JSONObject
import org.json.JSONTokener

val SITES = listOf("tiktok", "reels", "shorts")

/**
 * The three pages, drawn by the system itself. Only the page in front is visible;
 * hidden pages use no drawing time.
 */
@SuppressLint("ViewConstructor")
class Pages(
    private val act: Activity,
    private val script: String,
    private val event: (JSONObject) -> Unit,
    private val crashed: () -> Unit,
) : FrameLayout(act) {
    private val web = HashMap<String, WebView>()
    private val shown = HashSet<String>()
    private val curtain = View(act).apply { setBackgroundColor(Color.BLACK); translationZ = 2f; visibility = GONE }
    private val ease = DecelerateInterpolator(1.6f)
    private var front: String? = null
    private var peek: String? = null
    private var from = 0
    private val polled = HashMap<String, Long>()
    private var dead = false
    var sliding = false; private set

    init {
        for (s in SITES) web[s] = page(s).also { addView(it, LayoutParams(MATCH, MATCH)) }
        addView(curtain, LayoutParams(MATCH, MATCH))
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun page(site: String) = WebView(act).apply {
        setBackgroundColor(Color.BLACK)
        visibility = INVISIBLE
        isVerticalScrollBarEnabled = false
        overScrollMode = OVER_SCROLL_NEVER
        settings.javaScriptEnabled = true
        settings.domStorageEnabled = true
        settings.mediaPlaybackRequiresUserGesture = false
        settings.allowFileAccess = false
        settings.allowContentAccess = false
        webChromeClient = object : WebChromeClient() {
            // Without it Android draws a big grey play sign over each new video.
            override fun getDefaultVideoPoster(): Bitmap = Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888)
        }
        webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(v: WebView, r: WebResourceRequest) = !Native.mayOpen(r.url.toString())
            override fun onPageStarted(v: WebView, url: String, icon: Bitmap?) = inject(v)
            override fun onPageFinished(v: WebView, url: String) { inject(v); accounts() }
            override fun doUpdateVisitedHistory(v: WebView, url: String, reload: Boolean) =
                event(JSONObject().put("t", "url").put("site", site).put("url", url))
            // All pages share one process, so all of them are gone, and each one reports it.
            override fun onRenderProcessGone(v: WebView, d: RenderProcessGoneDetail): Boolean {
                if (!dead) { dead = true; crashed() }
                return true
            }
        }
    }

    private fun WebView.inject(v: WebView) {
        val site = web.entries.firstOrNull { it.value === v }?.key ?: return
        v.evaluateJavascript(script) { event(JSONObject().put("t", "injected").put("site", site)) }
    }

    /** Looks only whether a site's session cookie exists. */
    fun accounts() {
        val jar = CookieManager.getInstance()
        fun has(url: String, name: String) =
            jar.getCookie(url)?.split(';')?.any { it.trim().startsWith("$name=") && it.trim().length > name.length + 1 } == true
        event(JSONObject().put("t", "accounts").put("signed", JSONObject()
            .put("tiktok", has("https://www.tiktok.com", "sessionid"))
            .put("reels", has("https://www.instagram.com", "sessionid"))
            .put("shorts", has("https://m.youtube.com", "LOGIN_INFO"))))
    }

    fun signOut(done: () -> Unit) {
        WebStorage.getInstance().deleteAllData()
        CookieManager.getInstance().removeAllCookies { CookieManager.getInstance().flush(); done() }
    }

    /** Asks the pages for their state: the one in front often, idle ones rarely. */
    fun poll(now: Long) {
        if (dead) return
        for ((s, w) in web) {
            val every = if (s == front) 250 else if (s in shown) 400 else 3000
            if (now - (polled[s] ?: 0) < every) continue
            polled[s] = now
            // An empty state tells the core that the page is something else, such as a sign-in page.
            w.evaluateJavascript("window.__ds?__ds.state():'{}'") { raw ->
                val json = runCatching { JSONTokener(raw).nextValue() as? String }.getOrNull() ?: return@evaluateJavascript
                event(JSONObject().put("t", "page").put("site", s).put("state", JSONObject(json)))
            }
        }
    }

    fun load(s: String, url: String) = web.getValue(s).loadUrl(url)
    fun eval(s: String, js: String) = web.getValue(s).evaluateJavascript("window.__ds&&__ds.$js", null)
    fun page() = front?.let { web[it] }

    fun show(s: String, on: Boolean) {
        if (on) shown += s else shown -= s
        web.getValue(s).visibility = if (on) VISIBLE else INVISIBLE
    }

    // ---------------------------------------------------------------- movement

    fun peek(s: String?) {
        peek = s
        s?.let { web.getValue(it).apply { translationY = this@Pages.height.toFloat(); translationZ = 1f; visibility = VISIBLE } }
    }

    fun drag(dy: Float) {
        front?.let { web.getValue(it).translationY = dy }
        peek?.let { web.getValue(it).translationY = dy + height }
    }

    fun release() {
        val h = height.toFloat()
        val p = peek
        front?.let { slide(it, 0f) {} }
        p?.let { s -> slide(s, h) { if (s != front && s !in shown) web.getValue(s).visibility = INVISIBLE } }
        peek = null
    }

    private fun slide(s: String, to: Float, end: () -> Unit) {
        web.getValue(s).animate().translationY(to).setDuration(230).setInterpolator(ease).withEndAction(end).start()
    }

    /** Brings [s] to the front; [end] runs when the slide is over. */
    fun front(s: String, via: String, end: () -> Unit) {
        val old = front
        val h = height.toFloat()
        val view = web.getValue(s)
        front = s
        peek = null
        web.values.forEach { it.animate().cancel() }
        view.visibility = VISIBLE
        val over = {
            sliding = false
            for ((k, w) in web) { w.translationY = 0f; w.translationZ = if (k == s) 1f else 0f }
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
            "wait_up", "wait_down" -> {
                sliding = true
                from = if (via == "wait_up") 1 else -1
                val leave = old ?: s
                web.getValue(leave).animate().translationY(-from * h).setDuration(200).setInterpolator(ease).withEndAction {
                    curtain.visibility = VISIBLE
                    over()
                }.start()
            }
            else -> { curtain.visibility = GONE; over() }
        }
    }

    fun reveal() {
        if (curtain.visibility != VISIBLE) return
        curtain.visibility = GONE
        front?.let { web.getValue(it).translationY = from * height.toFloat(); slide(it, 0f) {} }
    }

    fun destroy() {
        for (w in web.values) { removeView(w); w.destroy() }
        web.clear()
    }
}
