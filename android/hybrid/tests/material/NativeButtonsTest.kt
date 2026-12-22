package exact.android

import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.os.SystemClock
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.Button
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.Switch
import exact.android.images.ImageStore
import org.junit.After
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.util.concurrent.FutureTask
import java.util.concurrent.TimeUnit

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 36, 37], manifest = Config.NONE, qualifiers = "mdpi")
class NativeButtonsTest {
    private val controller = Robolectric.buildActivity(Activity::class.java).setup()
    private val activity = controller.get()
    private val sent = mutableListOf<Int>()
    private val scene = SceneState()
    private val button = SceneNode(1).apply {
        kind = KIND_BUTTON
        role = ROLE_BUTTON
        flags = FLAG_PRESSABLE
        width = 120f
        height = 48f
        children = intArrayOf(2)
    }
    private val face = SceneNode(2).apply {
        parentId = button.id
        kind = KIND_TEXT
        text = "Continue"
    }
    private val images = ImageStore(activity, activity.assets, HttpTransport({ error("No HTTP") }, false), { it }) {}
    private val dispatch: (Long, Int, Int) -> Unit = { _, id, _ -> sent.add(id) }
    private val canvas = ExactCanvasView(
        activity, scene, TextMeasurer(1f), images, ExactVectorRenderer(activity.assets), ExactThemeState(),
        dispatch, { _, _ -> }, { _, _, _, _, _ -> }, {},
    )
    private val page = FrameLayout(activity)
    private val press = NativePress(scene, canvas, dispatch)
    private val root = ExactControls(page, scene, press, canvas)

    init {
        scene.nodes[button.id] = button
        scene.nodes[face.id] = face
        scene.roots = intArrayOf(button.id)
        page.addView(canvas)
        activity.setContentView(root)
        controller.windowFocusChanged(true)
        update()
    }

    @After fun finish() {
        root.clear()
        images.shutdown()
        controller.pause().stop().destroy()
    }

    private fun update() {
        scene.revision++
        root.sync()
        canvas.onSceneUpdated()
        val events = Thread.getAllStackTraces().keys.filterIsInstance<HandlerThread>().single { it.name == "WindowPress" }
        FutureTask { Unit }.also { check(Handler(events.looper).post(it)) }.get(3, TimeUnit.SECONDS)
        repeat(3) { shadowOf(Looper.getMainLooper()).idle() }
    }

    private fun focus(): Button {
        val target = (0 until canvas.childCount).map(canvas::getChildAt).filterIsInstance<Button>().single()
        check(target.text.toString() == face.text)
        check(target.importantForAccessibility == View.IMPORTANT_FOR_ACCESSIBILITY_NO)
        check(target.requestFocusFromTouch() && canvas.findFocus() === target)
        return target
    }

    @GraphicsMode(GraphicsMode.Mode.NATIVE)
    @Test fun fittedCaptionKeepsItsFrameAndWrapsOnTheCanvas() {
        button.kind = KIND_PRESSABLE
        face.x = 14f
        face.y = 14f
        face.width = 92f
        face.height = 20f
        face.fontSize = 16f
        update()
        val caption = focus()
        check(caption.layout.width == 92 && caption.width == 120)
        val frame = SceneNode(3).apply {
            parentId = button.id
            children = button.children
            width = button.width
            height = 34f
            y = 7f
            bgColor = Color.WHITE
        }
        scene.nodes[frame.id] = frame
        button.children = intArrayOf(frame.id)
        face.parentId = frame.id
        face.y = 7f
        update()
        check(focus().height == 48)
        val image = Bitmap.createBitmap(120, 48, Bitmap.Config.ARGB_8888)
        canvas.layout(0, 0, 120, 48)
        canvas.draw(Canvas(image))
        // A focused button can tint both the background and the transparent hit margin.
        val fill = image.getPixel(10, 7)
        check(Color.alpha(fill) == 255 && Color.alpha(image.getPixel(10, 6)) < 255)
        check(image.getPixel(10, 40) == fill && Color.alpha(image.getPixel(10, 41)) < 255)
        check((15..105).any { x -> (12..36).any { y -> image.getPixel(x, y) != fill } })
        fun checkCanvas() {
            update()
            check((0 until canvas.childCount).none { canvas.getChildAt(it) is Button })
        }
        frame.y = 0f
        checkCanvas()
        button.children = frame.children
        face.parentId = button.id
        face.y = 14f
        face.width = 0.49f
        face.x = (button.width - face.width) / 2
        face.maxLines = 1
        checkCanvas()
        face.width = 92f
        face.x = 14f
        face.maxLines = 0
        face.text = "Allow this caption to occupy multiple lines"
        checkCanvas()
    }

    @Test fun aSheetOwnsItsPressUntilDismissal() {
        val sheet = SceneNode(3).apply {
            flags = FLAG_DIALOG_ROOT
            children = intArrayOf(button.id)
            width = 320f
            height = 480f
        }
        button.parentId = sheet.id
        scene.nodes[sheet.id] = sheet
        scene.roots = intArrayOf(sheet.id)
        val surface = ExactCanvasView(
            activity, scene, TextMeasurer(1f), images, ExactVectorRenderer(activity.assets), ExactThemeState(),
            dispatch, { _, _ -> }, { _, _, _, _, _ -> }, {},
        ).apply { renderRootOverride = sheet.id }
        activity.setContentView(surface)
        surface.onSceneUpdated()
        update()
        check((0 until surface.childCount).any { surface.getChildAt(it) is Button })
        fun tap() {
            touch(MotionEvent.ACTION_DOWN, target = surface)
            touch(MotionEvent.ACTION_UP, target = surface)
        }
        tap()
        update()
        check(sent == listOf(button.id))
        tap()
        activity.setContentView(root)
        update()
        check(sent == listOf(button.id))
        check(surface.buttons == null)
    }

    private fun key(action: Int) {
        if (action == KeyEvent.ACTION_DOWN) {
            SystemClock.sleep(2)
            pressedAt = SystemClock.uptimeMillis()
        }
        check(root.dispatchKeyEvent(KeyEvent(pressedAt, SystemClock.uptimeMillis(), action, KeyEvent.KEYCODE_SPACE, 0)))
    }

    @Test fun activationKeepsItsOriginalTarget() {
        focus()
        key(KeyEvent.ACTION_DOWN)
        face.text = "Previous"
        update()
        focus()
        key(KeyEvent.ACTION_UP)
        key(KeyEvent.ACTION_DOWN)
        root.interrupt()
        key(KeyEvent.ACTION_UP)
        update()
        check(sent.isEmpty())
        key(KeyEvent.ACTION_DOWN)
        check(canvas.accessibilityNodeProvider.performAction(button.id, AccessibilityNodeInfo.ACTION_CLICK, null))
        key(KeyEvent.ACTION_UP)
        update()
        check(sent == listOf(button.id))
        key(KeyEvent.ACTION_DOWN)
        key(KeyEvent.ACTION_UP)
        update()
        check(sent == listOf(button.id, button.id))
    }

    @Test fun secondaryInputCannotActivate() {
        for (state in listOf(MotionEvent.BUTTON_STYLUS_PRIMARY, MotionEvent.BUTTON_SECONDARY, MotionEvent.BUTTON_PRIMARY)) {
            SystemClock.sleep(500)
            val down = SystemClock.uptimeMillis()
            val stylus = state == MotionEvent.BUTTON_STYLUS_PRIMARY
            val pointer = MotionEvent.PointerProperties().apply {
                id = 0
                toolType = if (stylus) MotionEvent.TOOL_TYPE_STYLUS else MotionEvent.TOOL_TYPE_MOUSE
            }
            val pos = MotionEvent.PointerCoords().apply {
                x = 30f
                y = 24f
            }
            val source = if (stylus) InputDevice.SOURCE_STYLUS else InputDevice.SOURCE_MOUSE
            for (action in listOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP)) {
                val event = MotionEvent.obtain(down, down, action, 1, arrayOf(pointer), arrayOf(pos),
                    0, if (action == MotionEvent.ACTION_DOWN) state else 0, 1f, 1f, 0, 0, source, 0)
                try { check(root.dispatchTouchEvent(event)) } finally { event.recycle() }
            }
            update()
            check(sent.size == if (state == MotionEvent.BUTTON_PRIMARY) 1 else 0) { "state $state sent $sent" }
        }
    }

    private var pressedAt = 0L

    private fun touch(action: Int, delay: Long = 2, target: View = root) {
        if (action == MotionEvent.ACTION_DOWN) {
            SystemClock.sleep(delay)
            pressedAt = SystemClock.uptimeMillis()
        }
        val event = MotionEvent.obtain(pressedAt, SystemClock.uptimeMillis(), action, 30f, 24f, 0)
        check(target.dispatchTouchEvent(event))
        event.recycle()
    }

    @Test fun aCanceledTapCannotFallThroughToTheCanvas() {
        face.kind = KIND_IMAGE
        update()
        touch(MotionEvent.ACTION_DOWN)
        root.interrupt()
        touch(MotionEvent.ACTION_UP)
        update()
        check(sent.isEmpty())
        touch(MotionEvent.ACTION_DOWN)
        touch(MotionEvent.ACTION_UP)
        update()
        check(sent == listOf(button.id))
    }

    @Test fun aCoveredButtonKeepsItsViewButRetiresItsPress() {
        val child = focus()
        touch(MotionEvent.ACTION_DOWN)
        touch(MotionEvent.ACTION_UP)
        touch(MotionEvent.ACTION_DOWN)
        canvas.isAnnouncementSurfaceActive = { false }
        canvas.onSurfaceActivityChanged(false)
        check(child.parent === canvas && !child.isFocusable)
        canvas.isAnnouncementSurfaceActive = { true }
        canvas.onSurfaceActivityChanged(true)
        touch(MotionEvent.ACTION_UP)
        update()
        check(sent.isEmpty() && focus() === child)
    }

    @Test fun navigationRetiresQueuedAndHeldPageTaps() {
        val tab = SceneNode(3).apply {
            role = ROLE_TAB
            flags = FLAG_PRESSABLE
        }
        scene.nodes[tab.id] = tab
        touch(MotionEvent.ACTION_DOWN)
        touch(MotionEvent.ACTION_UP)
        touch(MotionEvent.ACTION_DOWN)
        press.begin(tab)()
        touch(MotionEvent.ACTION_UP)
        update()
        check(sent == listOf(tab.id)) { "Navigation dispatched $sent" }
        touch(MotionEvent.ACTION_DOWN, 500)
        touch(MotionEvent.ACTION_UP)
        update()
        check(sent == listOf(tab.id, button.id))
    }

    @Test fun compositionCancelsStaleActionsAndKeepsAnUnchangedNavigationPress() {
        val field = SceneNode(3).apply {
            kind = KIND_FIELD
            text = "old"
            y = 72f
            width = 160f
            height = 44f
            fontSize = 16f
        }
        scene.nodes[field.id] = field
        scene.roots = intArrayOf(button.id, field.id)
        scene.editableIds.add(field.id)
        val fields = ExactFieldHost(
            activity, activity.packageName, page, scene, canvas,
            onDispatchText = { _, _, _, _, _, _ -> error("composition must remain local") },
            onDispatchFocus = { _, _, _, _ -> },
            onDispatchSubmit = { _, _, _, _, _, _ -> error("unexpected submit") },
        )
        fields.sync(false)
        val editor = (0 until page.childCount).map(page::getChildAt).filterIsInstance<EditText>().single()
        check(editor.requestFocusFromTouch())
        update()
        val input = checkNotNull(editor.onCreateInputConnection(android.view.inputmethod.EditorInfo()))
        val other = SceneNode(5).apply { flags = FLAG_PRESSABLE }
        scene.nodes[other.id] = other
        fun rewrite() {
            check(input.setComposingRegion(0, 3))
            check(input.commitText("old", 1))
        }
        val held = press.begin(other)
        rewrite()
        held()
        rewrite()
        update()
        check(sent == listOf(other.id))
        sent.clear()
        touch(MotionEvent.ACTION_DOWN)
        rewrite()
        touch(MotionEvent.ACTION_UP)
        update()
        check(sent.isEmpty())
        touch(MotionEvent.ACTION_DOWN, 500)
        check(input.setComposingText("A", 1))
        touch(MotionEvent.ACTION_UP)
        update()
        check(sent.isEmpty())
        touch(MotionEvent.ACTION_DOWN, 500)
        field.text = "B"
        fields.sync(false)
        touch(MotionEvent.ACTION_UP)
        update()
        check(sent == listOf(button.id))
    }

    @Test fun aReplacementCannotInheritThePreviousTap() {
        fun tap(delay: Long) {
            touch(MotionEvent.ACTION_DOWN, delay)
            touch(MotionEvent.ACTION_UP)
        }
        tap(1)
        face.text = "Previous"
        update()
        check(sent.isEmpty())
        tap(500)
        update()
        face.text = "Continue"
        update()
        tap(100)
        update()
        check(sent == listOf(button.id))
        tap(500)
        update()
        check(sent == listOf(button.id, button.id))
    }

    @Test fun switchKeepsTheAuthoredLabelAndWaitsForCheckedState() {
        val track = SceneNode(3).apply {
            kind = KIND_BOX
            flags = FLAG_AX_HIDDEN
            parentId = 4
            x = 52f
            width = 56f
            height = 32f
        }
        val row = SceneNode(4).apply {
            parentId = button.id
            width = button.width
            height = button.height
            children = intArrayOf(face.id, track.id)
        }
        face.parentId = row.id
        button.kind = KIND_PRESSABLE
        button.label = face.text
        button.role = ROLE_SWITCH
        button.children = intArrayOf(row.id)
        scene.nodes[row.id] = row
        scene.nodes[track.id] = track
        update()
        fun switches() = (0 until canvas.childCount).map(canvas::getChildAt).filterIsInstance<Switch>()
        val widget = switches().single()
        check(widget.importantForAccessibility == View.IMPORTANT_FOR_ACCESSIBILITY_NO)
        check(track.nativeControl && !row.nativeControl && !face.nativeControl && !widget.isChecked)
        check(widget.width == 120 && widget.paddingRight == 12 && widget.requestFocusFromTouch())
        key(KeyEvent.ACTION_DOWN)
        key(KeyEvent.ACTION_UP)
        update()
        check(sent == listOf(button.id) && !widget.isChecked)
        button.flags = button.flags or FLAG_AX_CHECKED
        update()
        check(switches().single() === widget && widget.isChecked)
        button.renderDirty = false
        widget.invalidate()
        check(button.renderDirty)
        val info = canvas.accessibilityNodeProvider.createAccessibilityNodeInfo(button.id)!!
        check(info.className == Switch::class.java.name)
        check(info.isCheckable && info.isChecked && info.childCount == 0)
        button.inert = true
        update()
        check(switches().single() === widget && !widget.isFocusable && track.nativeControl)
        check(canvas.accessibilityNodeProvider.createAccessibilityNodeInfo(button.id) == null)
        button.inert = false
        update()
        check(switches().single() === widget && widget.requestFocusFromTouch())
        key(KeyEvent.ACTION_DOWN)
        page.removeView(canvas)
        update()
        page.addView(canvas)
        update()
        val replacement = switches().single()
        check(replacement !== widget && replacement.requestFocusFromTouch())
        key(KeyEvent.ACTION_UP)
        update()
        check(sent == listOf(button.id))
        touch(MotionEvent.ACTION_DOWN)
        touch(MotionEvent.ACTION_UP)
        update()
        check(sent == listOf(button.id, button.id))
        button.flags = button.flags or FLAG_DISABLED
        update()
        check(!switches().single().isEnabled)
        val detail = SceneNode(5).apply {
            parentId = track.id
            kind = KIND_IMAGE
        }
        scene.nodes[detail.id] = detail
        track.children = intArrayOf(detail.id)
        update()
        check(switches().isEmpty() && !track.nativeControl)
        detail.kind = KIND_BOX
        update()
        check(switches().size == 1 && track.nativeControl)
        track.width = 10f
        update()
        check(switches().isEmpty() && !track.nativeControl)
        track.width = 56f
        update()
        check(switches().size == 1 && track.nativeControl)
        track.flags = 0
        update()
        check(switches().isEmpty() && !track.nativeControl)
    }
}
