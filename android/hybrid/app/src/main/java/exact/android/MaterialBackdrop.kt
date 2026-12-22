package exact.android

import android.app.UiModeManager
import android.graphics.Canvas
import android.graphics.Path
import android.graphics.RenderEffect
import android.graphics.RenderNode
import android.graphics.Shader
import android.os.Build
import android.view.View
import android.view.WindowManager
import android.view.accessibility.AccessibilityManager
import java.lang.reflect.Method
import java.nio.ByteBuffer
import java.util.function.Consumer
import kotlin.math.ceil

/** Only a new paint record can supply a backdrop. Omitting it clears the previous effect. */
internal fun SceneState.readBackdrops(buf: ByteBuffer) {
    if (buf.remaining() < 4 || buf.getInt(buf.position()) != 0x52554c42) return // BLUR
    buf.int
    check(buf.remaining() >= 4)
    val count = buf.int
    check(count in 1..buf.remaining() / 8)
    repeat(count) {
        val node = checkNotNull(nodes[buf.int])
        val radius = buf.float
        check(node.paintStamp == applyStamp && node.backdrop == null)
        check((node.bgColor ushr 24) in 1..254 && radius.isFinite() && radius > 0f)
        node.backdrop = MaterialBackdrop(radius)
        markEnclosingRowDirty(node.id)
    }
}

/** Opt this canvas into tinted glass and report availability until the caller unsubscribes. */
fun View.observeMaterialBackdrop(changed: (Boolean) -> Unit): () -> Unit {
    if (this !is ExactCanvasView || Build.VERSION.SDK_INT < 37 || Build.VERSION.SDK_INT_FULL < 3_700_002) {
        changed(false)
        return {}
    }
    // The host also compiles against API 36. Resolve the public 37.2 API only on a capable device.
    val effect = try {
        RenderNode::class.java.getMethod("setBackdropRenderEffect", RenderEffect::class.java)
    } catch (_: NoSuchMethodException) {
        null
    } catch (_: SecurityException) {
        null
    }
    if (effect == null) {
        changed(false)
        return {}
    }
    val wm = context.getSystemService(WindowManager::class.java)
    val ui = context.getSystemService(UiModeManager::class.java)
    val ax = context.getSystemService(AccessibilityManager::class.java)
    var active = true
    var previous: Boolean? = null
    fun update(attached: Boolean = isAttachedToWindow) {
        val enabled = active && attached && isHardwareAccelerated && wm?.isCrossWindowBlurEnabled == true &&
            ui != null && ui.contrast <= 0f && ax?.isHighContrastTextEnabled == false
        if (enabled == previous) return
        previous = enabled
        scene.backdropEffect = effect.takeIf { enabled }
        for (node in scene.nodes.values) {
            if (node.backdrop != null) scene.markEnclosingRowDirty(node.id)
        }
        invalidate()
        if (active) changed(enabled)
    }
    val window = Consumer<Boolean> { update() }
    val contrast = UiModeManager.ContrastChangeListener { update() }
    val text = AccessibilityManager.HighContrastTextStateChangeListener { update() }
    val attach = object : View.OnAttachStateChangeListener {
        override fun onViewAttachedToWindow(v: View) = update()
        override fun onViewDetachedFromWindow(v: View) = update(false)
    }
    addOnAttachStateChangeListener(attach)
    wm?.addCrossWindowBlurEnabledListener(context.mainExecutor, window)
    ui?.addContrastChangeListener(context.mainExecutor, contrast)
    ax?.addHighContrastTextStateChangeListener(context.mainExecutor, text)
    update()
    return {
        active = false
        removeOnAttachStateChangeListener(attach)
        wm?.removeCrossWindowBlurEnabledListener(window)
        ui?.removeContrastChangeListener(contrast)
        ax?.removeHighContrastTextStateChangeListener(text)
        update(false)
    }
}

internal class MaterialBackdrop(private val radius: Float) {
    private var layer: RenderNode? = null

    fun draw(canvas: Canvas, effect: Method, density: Float, width: Float, height: Float, path: Path?, tint: Int): Boolean {
        val node = layer ?: RenderNode("glass").also {
            val px = density * radius
            val blur = RenderEffect.createBlurEffect(px, px, Shader.TileMode.CLAMP)
            try {
                if (effect.invoke(it, blur) != true) return false
            } catch (_: ReflectiveOperationException) {
                return false
            }
            layer = it
        }
        // Record only the tint. HWUI samples the current destination on every replay.
        if (node.setPosition(0, 0, ceil(width).toInt(), ceil(height).toInt()) || !node.hasDisplayList()) {
            val target = node.beginRecording()
            try {
                target.drawColor(tint)
            } finally {
                node.endRecording()
            }
        }
        val saved = canvas.save()
        if (path == null) canvas.clipRect(0f, 0f, width, height) else canvas.clipPath(path)
        canvas.drawRenderNode(node)
        canvas.restoreToCount(saved)
        return true
    }
}
