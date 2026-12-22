package exact.android

import android.app.Activity
import android.os.Build
import android.os.SystemClock
import android.view.ViewTreeObserver

internal const val LAUNCH_THEME = true

internal fun Activity.prepareLaunch(ready: () -> Boolean) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return
    splashScreen.setOnExitAnimationListener { it.remove() }

    // The decor can draw before the first scene arrives from the owner thread.
    // Let an empty scene through after one second so it cannot hold the splash indefinitely.
    val decor = window.decorView
    val deadline = SystemClock.uptimeMillis() + 1_000
    decor.viewTreeObserver.addOnPreDrawListener(object : ViewTreeObserver.OnPreDrawListener {
        override fun onPreDraw(): Boolean {
            if (!ready() && SystemClock.uptimeMillis() < deadline) return false
            decor.viewTreeObserver.removeOnPreDrawListener(this)
            return true
        }
    })
}
