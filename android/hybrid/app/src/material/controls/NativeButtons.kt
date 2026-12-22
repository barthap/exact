package exact.android

import android.graphics.Canvas
import android.graphics.Point
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.widget.Button
import kotlin.math.ceil
import kotlin.math.roundToInt

// A sheet has its own WindowId and can remain visible after the page loses focus.
internal fun mountSheetButtons(
    canvas: ExactCanvasView,
    scene: SceneState,
    dispatch: (Long, Int, Int) -> Unit,
): NativeButtons {
    val press = NativePress(scene, canvas, dispatch)
    press.attach(canvas)
    return NativeButtons(canvas, scene, press)
}

internal interface ButtonFace {
    val widget: Button
    val replacesChildren: Boolean get() = true
    fun bind(node: SceneNode): Boolean
    fun release() {}
}

/** Children supply text layout, directional focus and framework click delivery.
 * Keep the scene clip, z order, virtual accessibility node and gesture recognizers. */
internal class NativeButtons(
    private val view: ExactCanvasView,
    private val scene: SceneState,
    private val press: NativePress,
) : NativeControl {
    private val children = mutableMapOf<Int, Mounted>()
    private val density = view.resources.displayMetrics.density
    private val position = Point()
    private val taps = ButtonTaps()
    private var touch: (() -> Unit)? = null
    private var edit = 0L
    private var key = KeyEvent.KEYCODE_UNKNOWN
    private var held: Mounted? = null

    init {
        view.buttons = this
    }

    private inner class Caption(label: SceneNode) : Button(view.context, null, 0), ButtonFace {
        override val widget get() = this
        val paintAt = label.parentId

        init {
            gravity = Gravity.CENTER
            includeFontPadding = false
            setSingleLine()
            setHorizontallyScrolling(false)
            ellipsize = TextUtils.TruncateAt.END
            text = label.text
        }

        override fun dispatchTouchEvent(event: MotionEvent) = false

        override fun bind(node: SceneNode): Boolean {
            val label = face(node) ?: return false
            if (paintAt != label.parentId || !TextUtils.equals(text, label.text)) return false
            val horizontal = when {
                node.kind == KIND_BUTTON || label.textAlign == 1 -> Gravity.CENTER_HORIZONTAL
                label.textAlign == 2 -> Gravity.RIGHT
                else -> Gravity.LEFT
            }
            gravity = Gravity.CENTER_VERTICAL or horizontal
            val paint = view.buttonPaint(label)
            if (currentTextColor != paint.color) setTextColor(paint.color)
            if (textSize != paint.textSize) setTextSize(TypedValue.COMPLEX_UNIT_PX, paint.textSize)
            if (typeface != paint.typeface) typeface = paint.typeface
            if (letterSpacing != paint.letterSpacing) letterSpacing = paint.letterSpacing
            if (fontFeatureSettings != paint.fontFeatureSettings) fontFeatureSettings = paint.fontFeatureSettings
            if (paintFlags != paint.flags) paintFlags = paint.flags
            val w = (node.shownWidth * density).roundToInt()
            val content = if (node.kind == KIND_BUTTON) w else (label.shownWidth * density).roundToInt()
            if (content <= 0) return false
            val inset = (w - content).coerceAtLeast(0)
            setPadding(inset / 2, 0, inset - inset / 2, 0)
            return true
        }
    }

    private inner class Mounted(val node: SceneNode, val face: ButtonFace) {
        val widget = face.widget
        val generation = node.generation
        var activate: (() -> Unit)? = null

        init {
            widget.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            widget.setOnClickListener {
                val action = activate
                interrupt()
                if (children[node.id] === this) action?.invoke()
            }
            widget.setOnFocusChangeListener { _, focused ->
                if (!focused && held === this) interrupt()
                scene.markEnclosingRowDirty(node.id)
                view.invalidate()
            }
            widget.setOnKeyListener { _, code, event ->
                if (code != KeyEvent.KEYCODE_ENTER && code != KeyEvent.KEYCODE_NUMPAD_ENTER &&
                    code != KeyEvent.KEYCODE_DPAD_CENTER && code != KeyEvent.KEYCODE_SPACE
                ) return@setOnKeyListener false
                if (event.action == KeyEvent.ACTION_DOWN && event.repeatCount == 0 && event.hasNoModifiers() &&
                    widget.isFocused && widget.hasWindowFocus() && !view.backInProgress() && touch == null
                ) {
                    interrupt()
                    key = code
                    activate = begin(node, event.downTime)
                    held = this
                    widget.isPressed = true
                } else if (event.action == KeyEvent.ACTION_UP && held === this && code == key) {
                    if (!event.isCanceled && event.hasNoModifiers() && widget.isFocused && widget.hasWindowFocus()) {
                        widget.performClick()
                    }
                    interrupt()
                }
                true
            }
        }

        fun place(active: Boolean) {
            if (node.inert && widget.isFocusable) invalidatePress(canvasOnly = true)
            widget.isFocusable = active && !node.inert
            val w = (node.shownWidth * density).roundToInt()
            val h = (node.shownHeight * density).roundToInt()
            // The canvas still draws the row when a modal removes it from accessibility.
            if (node.inert) position.set(widget.left, widget.top) else view.ax.exposedPosition(node.id, position)
            val x = position.x
            val y = position.y
            if (widget.isLayoutRequested || w != widget.width || h != widget.height) {
                fun exact(size: Int) = View.MeasureSpec.makeMeasureSpec(size, View.MeasureSpec.EXACTLY)
                widget.measure(exact(w), exact(h))
                widget.layout(x, y, x + w, y + h)
            } else {
                widget.offsetLeftAndRight(x - widget.left)
                widget.offsetTopAndBottom(y - widget.top)
            }
        }
    }

    private fun face(node: SceneNode) = scene.plainButton(node) {
        view.buttonPaint(it).measureText(it.text) <= ceil(it.shownWidth * density)
    }

    private fun createFace(node: SceneNode): ButtonFace? =
        face(node)?.let(::Caption) ?: scene.switchFace(view, node)

    override fun sync() = place(rebind = true)

    fun place(rebind: Boolean = false) {
        val active = view.isAnnouncementSurfaceActive()
        if (!active && rebind) invalidatePress(canvasOnly = true)
        val visible = if (view.isAttachedToWindow) view.exposedAccessibilityIds() else emptySet()
        val prior = children.iterator()
        while (prior.hasNext()) {
            val (id, child) = prior.next()
            val node = scene.nodes[id]
            if (node === child.node && node.generation == child.generation &&
                (id in visible || node.inert && !node.isCovered && view.isAttachedToWindow) &&
                (!rebind || child.face.bind(node))
            ) {
                child.place(active)
                continue
            }
            if (held === child) interrupt()
            prior.remove()
            child.face.release()
            view.removeView(child.widget)
            scene.markEnclosingRowDirty(id)
        }
        for (id in visible) {
            if (id in children) continue
            val node = scene.nodes[id] ?: continue
            val face = createFace(node) ?: continue
            if (!face.bind(node)) continue
            val child = Mounted(node, face)
            children[id] = child
            scene.markEnclosingRowDirty(id)
            view.addView(child.widget)
            child.place(active)
        }
    }

    fun draw(canvas: Canvas, node: SceneNode): Boolean {
        // Keep the full control as the target, but draw after its inset background.
        val face = if (node.isPressable) children[node.id]?.face else children[node.parentId]?.face as? Caption
        if (face == null || face is Caption && face.paintAt != node.id) return false
        val child = face.widget
        val save = canvas.save()
        if (!node.isPressable) canvas.translate(-node.shownX * density, -node.shownY * density)
        canvas.clipRect(0, 0, child.width, child.height)
        child.draw(canvas)
        canvas.restoreToCount(save)
        return face.replacesChildren
    }

    private fun begin(node: SceneNode, down: Long, hit: () -> Boolean = { true }): () -> Unit {
        val target = children[node.id]
        val name = node.label
        val originalEdit = edit
        return press.begin(node, view.renderRootOverride, down) {
            edit == originalEdit && children[node.id] === target && node.label == name && hit()
        }
    }

    fun down(id: Int, event: MotionEvent) {
        interrupt()
        val node = scene.nodes[id] ?: return
        val child = children[id]
        val x = event.x / density
        val y = event.y / density
        val action = begin(node, event.downTime) { view.hitTest(x, y).pressableId == id }
        if (child == null) {
            touch = action
        } else {
            child.activate = action
            held = child
            touch = { if (children[id] === child) child.widget.performClick() }
        }
    }

    fun release(hit: CanvasHitResult?, event: MotionEvent) {
        val action = touch ?: return
        val node = hit?.let { scene.nodes[it.pressableId] } ?: return interrupt()
        val expires = event.eventTime + ViewConfiguration.getDoubleTapTimeout()
        val name = children[node.id]?.widget?.text?.toString()?.ifEmpty { node.label } ?: node.label
        if (!taps.replaced(hit, node.role, name, event.downTime, expires, view.touchSlop / density)) action()
        interrupt()
    }

    // An IME may commit the same word when a toolbar takes focus. Retire
    // the canvas action without swallowing the click that moved focus.
    fun invalidatePress(canvasOnly: Boolean = false) {
        interrupt()
        edit++
        if (!canvasOnly) press.interrupt()
    }

    override fun interrupt() {
        touch = null
        held?.activate = null
        held?.widget?.isPressed = false
        held = null
        key = KeyEvent.KEYCODE_UNKNOWN
    }

    fun detach() {
        press.detach()
        clear()
    }

    override fun clear() {
        interrupt()
        for (child in children.values) {
            child.face.release()
            view.removeView(child.widget)
        }
        children.clear()
    }
}
