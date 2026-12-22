package exact.android

import android.os.Build
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsAnimation

/**
 * Follows the software keyboard frame by frame (LLP 1172.012 E10).
 *
 * The session lays out once, for the inset at the end of the animation. Each frame draws the boxes
 * that layout moved between their previous and committed places, by the inset on screen.
 */
internal class KeyboardMotion(private val scene: SceneState) {
    private class Box(val y: Float, val height: Float, val clipY: Float, val clipHeight: Float) {
        constructor(node: SceneNode) : this(node.y, node.height, node.clipY, node.clipH)

        operator fun minus(o: Box) = Box(y - o.y, height - o.height, clipY - o.clipY, clipHeight - o.clipHeight)
        val isZero get() = y == 0f && height == 0f && clipY == 0f && clipHeight == 0f
    }

    private class Shown(node: SceneNode) {
        val generation = node.generation
        val box = Box(node)
        val scrollY = node.scrollY
    }

    /** How far a node's previous place is from its committed one. */
    private class Shift(val generation: Int, val by: Box, val scrollY: Float, var committed: Box, var base: Float) {
        var written = base
    }

    private val shifts = HashMap<Int, Shift>()
    private var shown: Map<Int, Shown>? = null
    private var laidOut: WindowSample? = null
    private var animation: Any? = null
    private var onFrame: () -> Unit = {}
    private var keyboard = 0f
    private var startInset = 0f
    private var amount = 0f
    private var resume = 0f

    fun attach(root: View, onFrame: () -> Unit) {
        if (Build.VERSION.SDK_INT < 30) return
        this.onFrame = onFrame
        val density = root.resources.displayMetrics.density
        root.setWindowInsetsAnimationCallback(
            object : WindowInsetsAnimation.Callback(DISPATCH_MODE_CONTINUE_ON_SUBTREE) {
                override fun onPrepare(animation: WindowInsetsAnimation) {
                    if (animation.typeMask and WindowInsets.Type.ime() != 0) begin(animation)
                }

                override fun onProgress(insets: WindowInsets, running: MutableList<WindowInsetsAnimation>): WindowInsets {
                    move(insets.getInsets(WindowInsets.Type.ime()).bottom / density)
                    return insets
                }

                override fun onEnd(animation: WindowInsetsAnimation) {
                    // Reversing the keyboard ends one animation and prepares the next in the same call.
                    if (end(animation)) root.post(::settle)
                }
            },
        )
    }

    /**
     * Put every box at its committed place while a delta laid out for [window] is applied. Field
     * reveals and list placements then measure the layout at the end of the animation.
     */
    fun hold(window: WindowSample) {
        val previous = laidOut
        laidOut = window
        if (animation != null && previous != null && previous.keyboard != window.keyboard &&
            previous == window.copy(keyboard = previous.keyboard)
        ) {
            startInset = inset(if (shifts.isEmpty()) previous.keyboard else keyboard)
            shown = scene.nodes.mapValues { Shown(it.value) }
        }
        resume = amount
        present(0f)
        // Distances measured in another window, such as before a rotation, do not apply.
        if (shown == null && previous != window) shifts.clear()
    }

    /** Return the boxes to where the keyboard is. */
    fun release() {
        val old = shown
        shown = null
        if (animation == null) keyboard = laidOut!!.keyboard
        if (old == null) {
            shifts.entries.removeAll { scene.nodes[it.key]?.generation != it.value.generation }
            for ((id, shift) in shifts) shift.committed = Box(scene.nodes.getValue(id))
        } else {
            shifts.clear()
            for ((id, was) in old) {
                val node = scene.nodes[id] ?: continue
                if (node.generation != was.generation) continue
                val committed = Box(node)
                val by = was.box - committed
                val scrollY = was.scrollY - node.scrollY
                // A sheet places its own card for the keyboard.
                if (by.isZero && scrollY == 0f || inDialog(node)) continue
                shifts[id] = Shift(node.generation, by, scrollY, committed, node.scrollY)
            }
        }
        if (shifts.isEmpty()) return
        present(if (old == null) resume else remaining())
        onFrame()
    }

    /** Run [block] on committed geometry between frames. */
    fun <T> settled(block: () -> T): T {
        val at = amount
        if (at == 0f) return block()
        present(0f)
        return block().also { present(at) }
    }

    /** The height to decode a displaced image at. */
    fun imageHeight(node: SceneNode): Float? = if (amount == 0f) null else shifts[node.id]?.committed?.height

    fun begin(animation: Any) {
        this.animation = animation
    }

    fun move(keyboard: Float) {
        if (animation == null) return
        this.keyboard = keyboard
        if (shifts.isEmpty()) return
        present(remaining())
        onFrame()
    }

    fun end(animation: Any): Boolean {
        if (this.animation !== animation) return false
        this.animation = null
        return true
    }

    fun settle() {
        if (animation != null) return
        keyboard = laidOut?.keyboard ?: 0f
        if (shifts.isEmpty()) return
        present(0f)
        shifts.clear()
        onFrame()
    }

    /** The keyboard covers the system bar, so it displaces nothing until it is taller. */
    private fun inset(keyboard: Float) = maxOf(laidOut?.bottom ?: 0f, keyboard)

    private fun remaining(): Float {
        val end = inset(laidOut?.keyboard ?: 0f)
        return if (end == startInset) 0f else (end - inset(keyboard)) / (end - startInset)
    }

    private fun present(next: Float) {
        for ((id, shift) in shifts) {
            val node = scene.nodes[id] ?: continue
            val to = shift.committed
            val by = shift.by
            node.y = to.y + by.y * next
            node.height = (to.height + by.height * next).coerceAtLeast(0f)
            node.clipY = to.clipY + by.clipY * next
            node.clipH = to.clipHeight + by.clipHeight * next
            // The user or a delta can scroll meanwhile. Keep that travel in the committed position.
            shift.base += node.scrollY - shift.written
            node.scrollY = (shift.base + shift.scrollY * next).coerceIn(0f, node.maxScrollY)
            shift.written = node.scrollY
            val moved = by.height == 0f && by.clipY == 0f && by.clipHeight == 0f
            scene.markEnclosingRowDirty(if (moved) node.parentId else id)
        }
        amount = next
    }

    private fun inDialog(node: SceneNode): Boolean {
        var cur: SceneNode? = node
        while (cur != null) {
            if (cur.isDialogRoot) return true
            cur = scene.nodes[cur.parentId]
        }
        return false
    }
}
