package exact.android

import android.content.Context
import android.view.InputDevice
import android.view.MotionEvent
import android.view.ViewConfiguration

internal const val PRESS_DETAIL = true

// MotionEvent carries no click count. Compare successive downs like GestureDetector,
// but count only releases the canvas actually dispatches, without delaying a single tap.
internal class PressDetail(context: Context) {
    private val slop = ViewConfiguration.get(context).scaledDoubleTapSlop.toFloat()
    private var x = 0f
    private var y = 0f
    private var device = 0
    private var source = 0
    private var tool = 0
    private var node = 0
    private var generation = 0
    private var up = 0L
    private var count = 0
    private var prior = 0

    fun observe(event: MotionEvent) {
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                val dx = event.x - x
                val dy = event.y - y
                prior = if (event.eventTime - up in 0L..ViewConfiguration.getDoubleTapTimeout().toLong() &&
                    event.deviceId == device && event.source == source && event.getToolType(0) == tool &&
                    dx * dx + dy * dy < slop * slop
                ) count else 0
                count = 0
                x = event.x
                y = event.y
                source = event.source
                device = event.deviceId
                tool = event.getToolType(0)
            }
            MotionEvent.ACTION_POINTER_DOWN, MotionEvent.ACTION_CANCEL -> {
                prior = 0
                count = 0
            }
        }
    }

    fun release(event: MotionEvent, id: Int, gen: Int): Int {
        if (!event.isFromSource(InputDevice.SOURCE_CLASS_POINTER)) return 0
        count = if (node == id && generation == gen) prior + 1 else 1
        node = id
        generation = gen
        up = event.eventTime
        return count
    }
}
