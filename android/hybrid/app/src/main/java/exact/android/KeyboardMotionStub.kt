@file:Suppress("UNUSED_PARAMETER", "NOTHING_TO_INLINE")

package exact.android

import android.view.View

internal class KeyboardMotion(scene: SceneState) {
    inline fun attach(root: View, onFrame: () -> Unit) {}
    inline fun hold(window: WindowSample) {}
    inline fun release() {}
    inline fun <T> settled(block: () -> T): T = block()
    inline fun imageHeight(node: SceneNode): Float? = null
}
