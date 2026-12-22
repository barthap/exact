package exact.android

import android.app.Activity

internal const val LAUNCH_THEME = false

internal fun Activity.prepareLaunch(ready: () -> Boolean) = Unit
