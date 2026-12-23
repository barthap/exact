@file:Suppress("UNUSED_PARAMETER")

package exact.android

import android.graphics.Canvas
import android.graphics.Paint

internal const val PROGRESS = false

internal fun Canvas.drawProgress(
    node: SceneNode, w: Float, h: Float, density: Float, paint: Paint, timeMs: Long,
) {}

internal fun SceneState.ringVisible(node: SceneNode, width: Float, height: Float, root: Int) = false
