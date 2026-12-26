package com.yova.vedora

import android.content.Context
import androidx.appcompat.app.AppCompatDelegate

/** The theme chosen in Vedora's settings. Kept here as well, to be known before Rust has started. */
object Theme {
  private const val FILE = "look"
  private const val KEY = "theme"

  fun restore(context: Context) =
    apply(context.getSharedPreferences(FILE, Context.MODE_PRIVATE).getString(KEY, "system")!!)

  fun choose(context: Context, theme: String) {
    context.getSharedPreferences(FILE, Context.MODE_PRIVATE).edit().putString(KEY, theme).apply()
    apply(theme)
  }

  private fun apply(theme: String) = AppCompatDelegate.setDefaultNightMode(
    when (theme) {
      "light" -> AppCompatDelegate.MODE_NIGHT_NO
      "dark" -> AppCompatDelegate.MODE_NIGHT_YES
      else -> AppCompatDelegate.MODE_NIGHT_FOLLOW_SYSTEM
    }
  )
}
