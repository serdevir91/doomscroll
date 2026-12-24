package com.erdevirlabs.doomscroll

import android.app.Activity

/** The GitHub build has no shop: everything is free and there is no store page to rate. */
class Shop(@Suppress("UNUSED_PARAMETER") act: Activity, say: (String) -> Unit, changed: () -> Unit) {
    val open = false
    val owned = true
    val price: String? = null
    fun buy() {}
    fun restore(@Suppress("UNUSED_PARAMETER") manual: Boolean) {}
    fun rate(@Suppress("UNUSED_PARAMETER") asked: Boolean) {}
    fun close() {}
}
