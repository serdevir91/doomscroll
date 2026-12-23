package com.erdevirlabs.doomscroll

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Outline
import android.os.Handler
import android.os.Looper
import android.util.LruCache
import android.view.View
import android.view.ViewOutlineProvider
import android.widget.ImageView
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.concurrent.Executors

/** Small pictures: creator avatars from memory, posters of liked and saved videos from disk. */
object Images {
    private val ui = Handler(Looper.getMainLooper())
    private val pool = Executors.newFixedThreadPool(3)
    private val memory = object : LruCache<String, Bitmap>(12 * 1024) {
        override fun sizeOf(k: String, v: Bitmap) = v.byteCount / 1024
    }

    private fun file(c: Context, url: String): File {
        // The signature in the query changes; the picture does not.
        val hash = MessageDigest.getInstance("SHA-1").digest(url.substringBefore('?').toByteArray())
        return File(File(c.filesDir, "posters").apply { mkdirs() }, hash.joinToString("") { "%02x".format(it) })
    }

    fun show(v: ImageView, url: String, width: Int) {
        if (v.tag == url) return
        v.tag = url
        v.setImageDrawable(null)
        if (!url.startsWith("https://")) return
        memory.get(url)?.let { v.setImageBitmap(it); return }
        val c = v.context.applicationContext
        pool.execute {
            val b = runCatching {
                val f = file(c, url)
                decode(if (f.exists()) f.readBytes() else fetch(url), width)
            }.getOrNull() ?: return@execute
            memory.put(url, b)
            ui.post { if (v.tag == url) v.setImageBitmap(b) }
        }
    }

    /** Stores a poster for the profile lists. */
    fun keep(c: Context, url: String) {
        if (!url.startsWith("https://")) return
        val app = c.applicationContext
        pool.execute { runCatching { file(app, url).let { if (!it.exists()) it.writeBytes(fetch(url)) } } }
    }

    private fun fetch(url: String): ByteArray {
        val c = URL(url).openConnection() as HttpURLConnection
        c.connectTimeout = 8000; c.readTimeout = 8000
        try {
            check(c.responseCode == 200)
            return c.inputStream.use { it.readBytes() }
        } finally {
            c.disconnect()
        }
    }

    private fun decode(b: ByteArray, width: Int): Bitmap? {
        val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(b, 0, b.size, o)
        var n = 1
        while (o.outWidth / (n * 2) >= width) n *= 2
        return BitmapFactory.decodeByteArray(b, 0, b.size, BitmapFactory.Options().apply { inSampleSize = n })
    }
}

fun View.rounded(radius: Float) {
    clipToOutline = true
    outlineProvider = object : ViewOutlineProvider() {
        override fun getOutline(v: View, o: Outline) = o.setRoundRect(0, 0, v.width, v.height, if (radius < 0) v.height / 2f else radius)
    }
}
