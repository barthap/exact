package exact.android

import android.animation.ValueAnimator
import android.os.Build

internal object MotionNative {
    @JvmStatic external fun set(handle: Long, reduced: Boolean, nowMs: Long): Boolean
}

internal class MotionPreference(private val changed: (Boolean) -> Unit) {
    private val initial = !ValueAnimator.areAnimatorsEnabled()
    private var reduced = initial
    private val listener = if (Build.VERSION.SDK_INT >= 33) {
        ValueAnimator.DurationScaleChangeListener { refresh() }
    } else null

    fun launchMotion(handle: Long) {
        if (initial) MotionNative.set(handle, true, 0)
    }

    fun resumeMotion() {
        if (listener != null) ValueAnimator.registerDurationScaleChangeListener(listener)
        refresh()
    }

    fun pauseMotion() {
        if (listener != null) ValueAnimator.unregisterDurationScaleChangeListener(listener)
    }

    private fun refresh() {
        val next = !ValueAnimator.areAnimatorsEnabled()
        if (next == reduced) return
        reduced = next
        changed(next)
    }
}

internal fun motionPreference(owner: OwnerGate, handle: () -> Long, nowMs: () -> Long, drain: () -> Unit) =
    MotionPreference { reduced ->
        owner.execute {
            val h = handle()
            if (h != 0L && MotionNative.set(h, reduced, nowMs())) drain()
        }
    }
