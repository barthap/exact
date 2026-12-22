package exact.android

import android.os.SystemClock
import android.view.View

/** One press stream per window. All callbacks run on its UI thread. */
internal class NativePress(
    private val scene: SceneState,
    private val active: () -> Boolean,
    private val defer: (() -> Unit) -> Unit,
    private val leavePage: () -> Unit = {},
    private val dispatch: (Long, Int, Int) -> Unit,
) {
    constructor(scene: SceneState, canvas: ExactCanvasView, dispatch: (Long, Int, Int) -> Unit) :
        this(scene, { canvas.isShown && canvas.hasWindowFocus() && canvas.isAnnouncementSurfaceActive() },
            { action -> canvas.post { action() } },
            {
                canvas.cancelActiveInteractionForPredictiveBack()
                canvas.buttons?.invalidatePress(canvasOnly = true)
            }, dispatch)

    private var guard: WindowPress? = null
    private var down: Long? = null

    fun attach(view: View) {
        guard = view.windowId?.let { WindowPress(it, view.viewTreeObserver, view.hasWindowFocus()) }
    }

    fun detach() {
        interrupt()
        guard?.close()
        guard = null
    }

    fun input(time: Long, action: () -> Boolean): Boolean {
        val previous = down
        down = time
        return try { action() } finally { down = previous }
    }

    private var held = 0L
    private var interval = 0L

    fun interrupt() {
        guard?.cancel()
        interval++
        held++
    }

    // Another control can activate between key down and key up. A completed click,
    // however, still belongs to its original target when the next finger lands.
    fun begin(
        node: SceneNode,
        root: Int? = null,
        downTime: Long? = down,
        stillCurrent: () -> Boolean = { true },
    ): () -> Unit {
        val sequence = ++held
        val epoch = interval
        val focus = guard
        focus?.begin(downTime ?: SystemClock.uptimeMillis())
        val session = scene.generation
        val id = node.id
        val generation = node.generation
        val mounted = node.mountedAt
        val visit = scene.enclosingEntryVisit(id)
        val revision = scene.revision
        fun live() = interval == epoch && scene.generation == session && scene.nodes[id] === node &&
            node.mountedAt == mounted && scene.enclosingEntryVisit(id) == visit &&
            isCanvasTargetLive(scene, id, generation, root ?: 0) &&
            node.isPressable && !node.isDisabled && active() && stillCurrent()
        if (!live()) return {}
        return release@{
            if (sequence != held) return@release
            held++
            if (!live()) return@release
            // A bar action supersedes page input waiting for the focus queue.
            if (root == null) leavePage()
            val send = { if (live()) dispatch(revision, id, generation) }
            if (focus == null) defer(send) else focus.afterFocusEvents(send)
        }
    }
}
