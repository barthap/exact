package exact.android

import android.content.res.ColorStateList
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Typeface
import android.os.Bundle
import android.text.TextUtils
import android.util.TypedValue
import android.view.Gravity
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.TextView
import android.widget.Toolbar
import kotlin.math.roundToInt

/** A toolbar can share a row with a pressable title or a search field still owned by the page. */
internal class NativeToolbars(
    private val page: FrameLayout,
    private val scene: SceneState,
    private val press: NativePress,
) : NativeControl {
    private val bars = mutableMapOf<Int, Bar>()
    private val symbols = ExactSymbolRenderer()
    private val density = page.resources.displayMetrics.density
    private val placement = FieldPlacement()
    private val overlap = RectF()

    private var previewing = false

    // Draw the moving page in the predictive snapshot. Keep the focused child
    // attached so cancelling the gesture needs no focus request.
    fun preview(active: Boolean) {
        if (active == previewing) return
        previewing = active
        for (bar in bars.values) bar.preview()
    }

    private fun claim(id: Int, owned: Boolean) {
        val node = scene.nodes[id] ?: return
        if (node.nativeControl == owned) return
        node.nativeControl = owned
        scene.markEnclosingRowDirty(id)
    }

    override fun interrupt() {
        for (bar in bars.values) bar.cancelPendingInputEvents()
    }

    override fun clear() {
        for (bar in bars.values) bar.unmount()
        bars.clear()
        previewing = false
        symbols.clear()
    }

    override fun sync() {
        val ids = scene.toolbarIds
        bars.entries.removeAll { (id, bar) ->
            if (ids?.contains(id) == true && bar.matches(scene.nodes[id])) false
            else {
                bar.unmount()
                true
            }
        }
        if (ids == null) return
        for (id in ids) {
            val node = scene.nodes[id] ?: continue
            val box = bounds(node)
            if (box == null || node.isScrollable || node.isPressable || scene.hasActiveModalEntry()) {
                bars.remove(id)?.unmount()
                continue
            }
            val bar = bars.getOrPut(id) { Bar(node).also { if (previewing) it.preview() } }
            bar.update(node, box)
        }
    }

    private fun bounds(node: SceneNode): Rect? {
        if (!isCanvasTargetLive(scene, node.id, node.generation) || scene.isEffectivelyAxHidden(node.id) ||
            !placement.resolve(scene, node, 0, density) ||
            placement.left > 0f || placement.top > 0f ||
            placement.right < node.width || placement.bottom < node.height) return null
        var ancestor: SceneNode? = node
        while (ancestor != null) {
            if (ancestor.canScrollX || ancestor.canScrollY ||
                scene.transforms.visual(ancestor.id, null) != null) return null
            ancestor = scene.nodes[ancestor.parentId]
        }
        val x = placement.x
        val y = placement.y
        if (node.role != ROLE_TOOLBAR && scene.coveredByLaterSibling(
                node.id, x, y, x + node.width, y + node.height,
                transformFor = { scene.transforms.visual(it, null) }, overlap = overlap,
            )
        ) return null
        fun px(n: Float) = (n * density).roundToInt()
        return Rect(px(x), px(y), px(x + node.width), px(y + node.height)).takeUnless { it.isEmpty }
    }

    private fun Rect.placement() = FrameLayout.LayoutParams(width(), height(), Gravity.TOP or Gravity.LEFT).also {
        it.leftMargin = left
        it.topMargin = top
    }

    private data class Slot(val node: Int, val generation: Int, val heading: Boolean)
    private inner class Bar(row: SceneNode) : Toolbar(page.context) {
        private val visit = scene.enclosingEntryVisit(row.id)
        private val generation = row.generation
        // A wrapped toolbar can have several rows of actions sharing one platform bar.
        private val content = FrameLayout(context)
        private val slots = mutableMapOf<Slot, View>()
        private var frame = Rect()

        init {
            setBackgroundColor(0)
            setContentInsetsAbsolute(0, 0)
            setTouchscreenBlocksFocus(false)
            addView(content, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        }

        fun matches(row: SceneNode?) = row != null && row.generation == generation &&
            scene.enclosingEntryVisit(row.id) == visit

        fun preview() {
            cancelPendingInputEvents()
            alpha = if (previewing) 0f else 1f
            importantForAccessibility = if (previewing) IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
                else IMPORTANT_FOR_ACCESSIBILITY_AUTO
            for (key in slots.keys) claim(key.node, !previewing)
        }

        override fun dispatchTouchEvent(event: MotionEvent) = !previewing && super.dispatchTouchEvent(event)

        fun unmount() {
            cancelPendingInputEvents()
            for (key in slots.keys) claim(key.node, false)
            page.removeView(this)
        }

        override fun onTouchEvent(event: MotionEvent) = false
        override fun onHoverEvent(event: MotionEvent) = false
        override fun shouldDelayChildPressedState() = false

        fun update(row: SceneNode, box: Rect) {
            val previous = slots.keys.toMutableSet()
            fun mount(node: SceneNode, depth: Int) {
                if (depth > MAX_SCENE_DEPTH || node.isScrollable || node.hasGesture ||
                    node.inert || node.isAxHidden || node.role == ROLE_TOOLBAR || node.isEditable ||
                    node.isDialogRoot || node.animatingLayout || scene.transforms.hasTransform(node.id)) return
                val heading = node.role == ROLE_HEADING && node.kind == KIND_TEXT && !node.isPressable
                val icon = node.children.singleOrNull()?.let(scene.nodes::get)
                if (!node.isPressable && !heading) {
                    for (id in node.children) scene.nodes[id]?.let { mount(it, depth + 1) }
                    return
                }
                if (heading) {
                    if (node.children.isNotEmpty() || node.text.isEmpty() || !node.singleLine) return
                } else if (node.role != ROLE_BUTTON || node.label.isBlank() || node.isPointerNone ||
                    icon?.kind != KIND_IMAGE || !icon.imageUrl.startsWith("exact-vec:") ||
                    !icon.hasTextColor || icon.width <= 0 || icon.height <= 0 || scene.transforms.hasTransform(icon.id)) return
                val rect = bounds(node)?.takeIf(box::contains) ?: return
                rect.offset(-box.left, -box.top)
                val key = Slot(node.id, node.generation, heading)
                previous.remove(key)
                val view = slots.getOrPut(key) {
                    if (heading) TextView(context).apply {
                        isAccessibilityHeading = true
                        isSingleLine = true
                        setHorizontallyScrolling(false)
                        ellipsize = TextUtils.TruncateAt.END
                        includeFontPadding = false
                    } else Action(node.id)
                }
                if (view is Action && !view.bind(node, checkNotNull(icon))) {
                    previous.add(key)
                    return
                }
                claim(key.node, !previewing)
                if (view.tag != rect || frame != box) {
                    view.cancelPendingInputEvents()
                    view.tag = rect
                    if (view.parent == null) content.addView(view, rect.placement())
                    else view.layoutParams = rect.placement()
                }
                if (view is TextView) {
                    view.gravity = Gravity.CENTER_VERTICAL or when (node.textAlign) {
                        1 -> Gravity.CENTER_HORIZONTAL
                        2 -> Gravity.END
                        else -> Gravity.START
                    }
                    view.typeface = Typeface.create(Typeface.DEFAULT, node.fontWeight.coerceIn(1, 1000), node.italic)
                    view.setTextSize(TypedValue.COMPLEX_UNIT_PX, node.fontSize * density)
                    if (node.hasTextColor) view.setTextColor(node.textColor)
                    if (view.text != node.text) view.text = node.text
                }
            }
            for (id in row.children) scene.nodes[id]?.let { mount(it, 0) }
            for (key in previous) {
                if (slots.keys.none { it.node == key.node && it !in previous }) {
                    claim(key.node, false)
                }
                content.removeView(slots.remove(key))
            }
            if (slots.isEmpty()) {
                page.removeView(this)
                return
            }
            if (frame != box || parent == null) {
                frame = box
                if (parent == null) page.addView(this, box.placement()) else layoutParams = box.placement()
            }
        }
    }

    private inner class Action(private val target: Int) :
        ImageButton(page.context, null, android.R.attr.actionButtonStyle) {
        private var release: (() -> Unit)? = null
        private var symbol = ""

        init {
            isFocusable = true
            setPadding(0, 0, 0, 0)
            scaleType = ScaleType.CENTER
            setOnClickListener {
                val send = release
                release = null
                if (!previewing && isShown && isEnabled) (send ?: begin())?.invoke()
            }
        }

        fun bind(node: SceneNode, icon: SceneNode): Boolean {
            val w = (icon.width * density).roundToInt()
            val h = (icon.height * density).roundToInt()
            if (symbol != icon.imageUrl || drawable?.intrinsicWidth != w || drawable?.intrinsicHeight != h) {
                if (w <= 0 || h <= 0 || icon.width > node.width || icon.height > node.height) return false
                val bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
                if (!symbols.draw(Canvas(bitmap), icon.imageUrl, -1, w.toFloat(), h.toFloat())) return false
                if (symbol != icon.imageUrl) cancelPendingInputEvents()
                setImageBitmap(bitmap)
                symbol = icon.imageUrl
            }
            if (imageTintList?.defaultColor != icon.textColor) imageTintList = ColorStateList.valueOf(icon.textColor)
            if (contentDescription != node.label) {
                cancelPendingInputEvents()
                contentDescription = node.label
                tooltipText = node.label
            }
            isSelected = node.isAxSelected || node.isAxPressed
            isEnabled = !node.isDisabled
            return true
        }

        private fun begin() = scene.nodes[target]?.let { node ->
            val label = node.label
            val glyph = symbol
            val placement = tag
            press.begin(node) {
                !previewing && isShown && node.nativeControl && node.label == label &&
                    symbol == glyph && tag === placement
            }
        }

        override fun onTouchEvent(event: MotionEvent): Boolean {
            if (event.buttonState and MotionEvent.BUTTON_PRIMARY.inv() != 0) {
                cancelPendingInputEvents()
                return true
            }
            fun outside(x: Float, y: Float) = x < 0 || y < 0 || x >= width || y >= height
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> release = begin()
                MotionEvent.ACTION_CANCEL -> release = null
                MotionEvent.ACTION_MOVE, MotionEvent.ACTION_UP -> {
                    // Adjacent actions share an edge. Android's touch slop can cross it,
                    // even on a release delivered without an intervening move.
                    if (outside(event.x, event.y) || (0 until event.historySize).any {
                            outside(event.getHistoricalX(it), event.getHistoricalY(it))
                        }) {
                        cancelPendingInputEvents()
                    }
                    if (event.actionMasked == MotionEvent.ACTION_UP && isPressed && release != null) {
                        isPressed = false
                        performClick()
                    }
                }
            }
            return super.onTouchEvent(event)
        }

        override fun onKeyDown(code: Int, event: KeyEvent): Boolean {
            if (previewing) return false
            if (event.repeatCount == 0 && (code == KeyEvent.KEYCODE_SPACE ||
                    code == KeyEvent.KEYCODE_ENTER || code == KeyEvent.KEYCODE_DPAD_CENTER ||
                    code == KeyEvent.KEYCODE_NUMPAD_ENTER)) release = begin()
            return super.onKeyDown(code, event)
        }

        override fun performAccessibilityAction(action: Int, arguments: Bundle?): Boolean {
            if (action == AccessibilityNodeInfo.ACTION_CLICK) cancelPendingInputEvents()
            return super.performAccessibilityAction(action, arguments)
        }

        override fun onCancelPendingInputEvents() {
            super.onCancelPendingInputEvents()
            isPressed = false
            release = null
        }
    }
}
