package com.erdevirlabs.doomscroll

import android.app.Activity
import android.app.PendingIntent
import android.content.Intent
import android.content.pm.PackageInstaller
import android.net.Uri
import android.os.Build
import android.provider.Settings
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL

/**
 * Updates from GitHub Releases. The request carries no data about the user.
 * Android checks that the new APK has the same signature and asks before it installs.
 */
class Updater(private val act: Activity, private val say: (String) -> Unit) {
    private var waiting: File? = null
    private var busy = false

    private fun open(url: String) = (URL(url).openConnection() as HttpURLConnection).apply {
        connectTimeout = 10_000; readTimeout = 20_000
        setRequestProperty("User-Agent", "doomscroll-android")
    }

    fun check(manual: Boolean) {
        if (busy) return
        Thread {
            val r = runCatching {
                val c = open(API)
                val body = try { c.inputStream.bufferedReader().readText() } finally { c.disconnect() }
                val version = act.packageManager.getPackageInfo(act.packageName, 0).versionName ?: "0"
                JSONObject(Native.update(body, version, Build.SUPPORTED_ABIS.joinToString(",")))
            }.getOrNull()
            act.runOnUiThread {
                if (act.isFinishing) return@runOnUiThread
                when {
                    r == null || r.has("error") -> if (manual) say("Could not check for updates.")
                    !r.has("version") -> if (manual) say("You have the newest version.")
                    else -> ask(act, "Doomscroll ${r.getString("version")} is out", "Your profile and sign-ins stay.", "Update") {
                        if (r.getString("apk").isEmpty()) act.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(r.getString("page"))))
                        else download(r.getString("apk"))
                    }
                }
            }
        }.start()
    }

    private fun download(url: String) {
        busy = true
        say("Downloading the update…")
        Thread {
            val file = runCatching {
                val out = File(act.cacheDir, "update.apk")
                val c = open(url)
                try {
                    check(c.responseCode == 200) { "HTTP ${c.responseCode}" }
                    c.inputStream.use { i -> out.outputStream().use { i.copyTo(it) } }
                    check(c.contentLengthLong < 0 || out.length() == c.contentLengthLong) { "download incomplete" }
                } finally { c.disconnect() }
                out
            }
            act.runOnUiThread {
                busy = false
                file.fold({ install(it) }, { say("Update failed: ${it.message}") })
            }
        }.start()
    }

    private fun install(apk: File) {
        if (!act.packageManager.canRequestPackageInstalls()) {
            waiting = apk
            say("Allow installs for Doomscroll, then come back.")
            act.startActivity(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${act.packageName}")))
            return
        }
        runCatching {
            val installer = act.packageManager.packageInstaller
            val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
            params.setAppPackageName(act.packageName)
            installer.openSession(installer.createSession(params)).use { s ->
                s.openWrite("doomscroll.apk", 0, apk.length()).use { o -> apk.inputStream().use { it.copyTo(o) }; s.fsync(o) }
                val back = Intent(act, act.javaClass).setAction(DONE)
                val flags = PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= 31) PendingIntent.FLAG_MUTABLE else 0
                s.commit(PendingIntent.getActivity(act, 0, back, flags).intentSender)
            }
        }.onFailure { say("Update failed: ${it.message}") }
    }

    fun onResume() {
        val apk = waiting ?: return
        waiting = null
        if (act.packageManager.canRequestPackageInstalls()) install(apk)
    }

    /** Answer of the system installer. */
    fun onIntent(i: Intent) {
        if (i.action != DONE) return
        when (i.getIntExtra(PackageInstaller.EXTRA_STATUS, -999)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                @Suppress("DEPRECATION") val confirm = i.getParcelableExtra<Intent>(Intent.EXTRA_INTENT)
                confirm?.let { act.startActivity(it) }
            }
            PackageInstaller.STATUS_SUCCESS -> {}
            else -> say("The update was not installed.")
        }
    }

    fun close() {}

    private companion object {
        const val API = "https://api.github.com/repos/serdevir91/doomscroll/releases/latest"
        const val DONE = "com.erdevirlabs.doomscroll.INSTALLED"
    }
}
