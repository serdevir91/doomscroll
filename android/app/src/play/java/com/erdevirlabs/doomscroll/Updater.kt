package com.erdevirlabs.doomscroll

import android.app.Activity
import android.content.Intent
import com.google.android.play.core.appupdate.AppUpdateInfo
import com.google.android.play.core.appupdate.AppUpdateManagerFactory
import com.google.android.play.core.appupdate.AppUpdateOptions
import com.google.android.play.core.install.InstallStateUpdatedListener
import com.google.android.play.core.install.model.AppUpdateType
import com.google.android.play.core.install.model.InstallStatus
import com.google.android.play.core.install.model.UpdateAvailability

/** Google Play build: Play loads the update in the background, then the app starts again. */
class Updater(private val act: Activity, private val say: (String) -> Unit) {
    private val play = AppUpdateManagerFactory.create(act)
    private var offered = false
    private val listener = InstallStateUpdatedListener {
        if (it.installStatus() == InstallStatus.DOWNLOADED) restart()
        if (it.installStatus() == InstallStatus.FAILED) say("The update failed. Try again in Google Play.")
    }

    init { play.registerListener(listener) }

    fun check(manual: Boolean) {
        play.appUpdateInfo.addOnSuccessListener { i ->
            when {
                act.isFinishing -> {}
                i.installStatus() == InstallStatus.DOWNLOADED -> restart()
                i.updateAvailability() == UpdateAvailability.UPDATE_AVAILABLE && i.isUpdateTypeAllowed(AppUpdateType.FLEXIBLE) -> start(i)
                manual -> say("You have the newest version.")
            }
        }.addOnFailureListener { if (manual) say("Could not check for updates.") }
    }

    private fun start(i: AppUpdateInfo) {
        play.startUpdateFlowForResult(i, act, AppUpdateOptions.newBuilder(AppUpdateType.FLEXIBLE).build(), 1)
    }

    private fun restart() {
        if (offered || act.isFinishing) return
        offered = true
        ask(act, "The update is ready", "Doomscroll closes for a moment. Your profile and sign-ins stay.", "Restart") { play.completeUpdate() }
    }

    fun onResume() { play.appUpdateInfo.addOnSuccessListener { if (it.installStatus() == InstallStatus.DOWNLOADED) restart() } }
    fun onIntent(@Suppress("UNUSED_PARAMETER") i: Intent) {}
    fun close() = play.unregisterListener(listener)
}
