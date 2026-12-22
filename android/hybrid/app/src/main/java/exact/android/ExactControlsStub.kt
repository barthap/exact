@file:Suppress("NOTHING_TO_INLINE", "UNUSED_PARAMETER")

package exact.android

import android.graphics.Canvas
import android.view.MotionEvent
import android.widget.FrameLayout

internal const val NATIVE_CONTROLS = false
internal typealias ExactControls = FrameLayout

internal inline fun mountControls(
    page: FrameLayout,
    scene: SceneState,
    canvas: ExactCanvasView,
    dispatch: (Long, Int, Int) -> Unit,
): ExactControls? = null

internal inline fun ExactControls.preview(active: Boolean) {}
internal inline fun ExactControls.sync() {}
internal inline fun ExactControls.interrupt() {}
internal inline fun ExactControls.clear() {}

internal typealias NativeButtons = FrameLayout
internal inline fun mountSheetButtons(
    canvas: ExactCanvasView,
    scene: SceneState,
    dispatch: (Long, Int, Int) -> Unit,
): NativeButtons? = null
internal inline fun NativeButtons.detach() {}
internal inline fun NativeButtons.place() {}
internal inline fun NativeButtons.down(id: Int, event: MotionEvent) {}
internal inline fun NativeButtons.release(hit: CanvasHitResult?, event: MotionEvent) {}
internal inline fun NativeButtons.invalidatePress(canvasOnly: Boolean = false) {}
internal inline fun NativeButtons.draw(canvas: Canvas, node: SceneNode) = false
internal inline fun ExactControls.sheet(): FrameLayout? = null
