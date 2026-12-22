package exact.android

import android.view.KeyEvent
import android.view.MotionEvent
import android.view.WindowInsets
import android.widget.FrameLayout
import android.widget.LinearLayout

internal const val NATIVE_CONTROLS = true

internal interface NativeControl {
    fun sync()
    fun interrupt()
    fun clear()
}

internal fun mountControls(
    page: FrameLayout,
    scene: SceneState,
    canvas: ExactCanvasView,
    dispatch: (Long, Int, Int) -> Unit,
): ExactControls {
    val press = NativePress(scene, canvas, dispatch)
    return ExactControls(page, scene, press, canvas)
}

/** The page and its platform controls share a window and an input lifetime. */
internal class ExactControls(
    private val page: FrameLayout,
    scene: SceneState,
    private val press: NativePress,
    canvas: ExactCanvasView? = null,
) : LinearLayout(page.context), NativeControl {
    private val tabs = NativeTabs(this, scene, press)
    private val toolbars = NativeToolbars(page, scene, press)
    private var window: WindowInsets? = null
    private var delivered: WindowInsets? = null
    private val buttons = canvas?.let { NativeButtons(it, scene, press) }

    init {
        orientation = VERTICAL
        addView(page, LayoutParams(LayoutParams.MATCH_PARENT, 0, 1f))
        // Install before the page resize callback. It must see matching bounds and insets.
        page.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> deliverInsets() }
    }

    override fun dispatchApplyWindowInsets(insets: WindowInsets): WindowInsets {
        window = insets
        tabs.view?.dispatchApplyWindowInsets(insets)
        requestLayout()
        return insets
    }

    private fun deliverInsets() {
        val local = window?.inset(0, 0, 0, height - page.bottom) ?: return
        if (delivered != local) {
            delivered = local
            page.dispatchApplyWindowInsets(local)
        }
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        super.onLayout(changed, left, top, right, bottom)
        deliverInsets()
    }

    fun preview(active: Boolean) = toolbars.preview(active)

    override fun sync() {
        val before = tabs.view
        tabs.sync()
        toolbars.sync()
        if (before !== tabs.view) window?.let { tabs.view?.dispatchApplyWindowInsets(it) }
    }

    override fun interrupt() {
        buttons?.interrupt()
        press.interrupt()
        tabs.interrupt()
        toolbars.interrupt()
    }

    override fun clear() {
        buttons?.clear()
        interrupt()
        tabs.clear()
        toolbars.clear()
    }

    override fun onWindowFocusChanged(hasWindowFocus: Boolean) {
        interrupt()
        super.onWindowFocusChanged(hasWindowFocus)
    }

    private val guarded = canvas != null

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        if (guarded) press.attach(this)
    }

    override fun onDetachedFromWindow() {
        press.detach()
        super.onDetachedFromWindow()
    }

    private var blocked = false

    fun sheet() = object : FrameLayout(context) {
        override fun dispatchTouchEvent(event: MotionEvent): Boolean {
            tabs.observeSheet(this, event)
            return super.dispatchTouchEvent(event)
        }
    }

    override fun dispatchTouchEvent(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_DOWN) blocked = false
        if (blocked) return true
        if (tabs.consume(event) || event.actionMasked == MotionEvent.ACTION_POINTER_DOWN) {
            if (event.actionMasked == MotionEvent.ACTION_POINTER_DOWN) interrupt()
            blocked = true
            val cancel = MotionEvent.obtain(event).apply { action = MotionEvent.ACTION_CANCEL }
            try { super.dispatchTouchEvent(cancel) } finally { cancel.recycle() }
            return true
        }
        return press.input(event.downTime) { super.dispatchTouchEvent(event) }
    }

    override fun dispatchGenericMotionEvent(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_BUTTON_PRESS && event.actionButton != MotionEvent.BUTTON_PRIMARY) {
            interrupt()
        }
        return super.dispatchGenericMotionEvent(event)
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean =
        tabs.consume(event) || press.input(event.downTime) { super.dispatchKeyEvent(event) }
}
