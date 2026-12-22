package exact.android

import android.animation.ValueAnimator
import android.os.Build

internal const val EXACT_REDUCED_MOTION = true

internal object MotionNative {
    @JvmStatic external fun set(handle: Long, reduced: Boolean, nowMs: Long): Boolean
}

open class MotionActivity : PageActivity() {
    private lateinit var changed: (Boolean) -> Unit
    private val initial = !ValueAnimator.areAnimatorsEnabled()
    private var reduced = initial
    private val listener = if (Build.VERSION.SDK_INT >= 33) {
        ValueAnimator.DurationScaleChangeListener { refresh() }
    } else null

    internal fun bindMotion(owner: OwnerGate, handle: () -> Long, nowMs: () -> Long, drain: () -> Unit) {
        changed = { next ->
            owner.execute {
                val h = handle()
                if (h != 0L && MotionNative.set(h, next, nowMs())) drain()
            }
        }
    }

    internal fun launchMotion(handle: Long) {
        if (initial) MotionNative.set(handle, true, 0)
    }

    override fun onResume() {
        super.onResume()
        if (listener != null) ValueAnimator.registerDurationScaleChangeListener(listener)
        refresh()
    }

    override fun onPause() {
        if (listener != null) ValueAnimator.unregisterDurationScaleChangeListener(listener)
        super.onPause()
    }

    private fun refresh() {
        val next = !ValueAnimator.areAnimatorsEnabled()
        if (next == reduced) return
        reduced = next
        changed(next)
    }
}
