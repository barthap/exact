@file:Suppress("UNUSED_PARAMETER")
package exact.android

import android.content.Context
import android.view.MotionEvent

internal const val PRESS_DETAIL = false

internal class PressDetail(context: Context) {
    fun observe(event: MotionEvent) {}
    fun release(event: MotionEvent, id: Int, generation: Int) = 0
}
