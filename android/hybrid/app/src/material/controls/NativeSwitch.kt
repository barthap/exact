package exact.android

import android.view.ContextThemeWrapper
import android.view.MotionEvent
import android.widget.Switch
import kotlin.math.roundToInt

// The row is the sole action. Keep its authored label and icons, replacing
// only a trailing, decorative track. Other compositions stay on the canvas.
internal fun SceneState.switchFace(view: ExactCanvasView, node: SceneNode): ButtonFace? {
    if (node.role != ROLE_SWITCH) return null
    val dark = view.isDarkMode
    val theme = if (dark) android.R.style.Theme_Material else android.R.style.Theme_Material_Light
    return object : Switch(ContextThemeWrapper(view.context, theme)), ButtonFace {
        override val widget get() = this
        override val replacesChildren get() = false
        private var track: SceneNode? = null
        private val trackWidth: Int

        init {
            showText = false
            background = null
            // The theme can set switchMinWidth below the width of the thumb and track.
            measure(0, 0)
            trackWidth = measuredWidth
        }

        // The shared gesture recognizer owns scrolling and cancellation. A click
        // requests a change, but only the next scene can confirm its new value.
        override fun dispatchTouchEvent(event: MotionEvent) = false
        override fun toggle() = Unit

        // Each thumb frame is drawn inside the row's cached display list.
        override fun invalidate() {
            super.invalidate()
            if (isAttachedToWindow) {
                markEnclosingRowDirty(node.id)
                view.invalidate()
            }
        }

        override fun bind(node: SceneNode): Boolean {
            if (node.role != ROLE_SWITCH || node.isScrollable || node.inert ||
                !node.isPressable || node.isPointerNone || view.isDarkMode != dark
            ) return false
            val row = node.children.singleOrNull()?.let { nodes[it] } ?: node
            if (row.children.size < 2 || (row !== node && (row.kind != KIND_BOX || row.isPressable))) return false
            val end = nodes[row.children.last()] ?: return false
            if (end.kind != KIND_BOX || !end.isAxHidden || end.isPressable || end.isCovered ||
                end.opacity <= 0f || (track != null && track !== end)
            ) return false
            for (id in end.children) {
                val part = nodes[id] ?: return false
                if (part.kind != KIND_BOX || part.isPressable || part.children.isNotEmpty()) return false
            }
            val density = resources.displayMetrics.density
            val x = end.shownX + if (row === node) 0f else row.shownX
            val rtl = node.flags and FLAG_LAYOUT_RTL != 0
            val inset = if (rtl) x else node.shownWidth - x - end.shownWidth
            if (inset < -0.5f || end.shownWidth * density < trackWidth) return false
            layoutDirection = if (rtl) LAYOUT_DIRECTION_RTL else LAYOUT_DIRECTION_LTR
            setPaddingRelative(0, 0, (inset * density).roundToInt().coerceAtLeast(0), 0)
            isEnabled = !node.isDisabled
            if (isChecked != node.isAxChecked) isChecked = node.isAxChecked
            end.nativeControl = true
            track = end
            return true
        }

        override fun release() {
            track?.nativeControl = false
        }
    }
}
