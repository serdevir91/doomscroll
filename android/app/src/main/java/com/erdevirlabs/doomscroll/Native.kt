package com.erdevirlabs.doomscroll

/** Rust core (libdoomscroll.so): feed logic, taste, profile, update check. */
object Native {
    init { System.loadLibrary("doomscroll") }

    /** Opens the profile in [dir]; returns the script for the pages. */
    external fun open(dir: String): String
    /** One JSON event in; `{cmds, ui, view}` out. */
    external fun send(event: String): String
    external fun update(release: String, current: String, abis: String): String
    external fun mayOpen(url: String): Boolean
}
