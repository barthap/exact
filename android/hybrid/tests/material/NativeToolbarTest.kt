package exact.android

import android.app.Activity
import android.os.Looper
import android.os.SystemClock
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.TextView
import android.widget.Toolbar
import java.nio.ByteBuffer
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk=[29,36,37], manifest=Config.NONE, qualifiers="w360dp-h640dp-mdpi")
class NativeToolbarTest {
    @Test fun pressAndTitle() {
        val controller = Robolectric.buildActivity(Activity::class.java).setup()
        try {
            val activity = controller.get()
            val page = FrameLayout(activity)
            activity.setContentView(page)
            controller.visible().windowFocusChanged(true)
            val s = SceneState()
            val row = SceneNode(4).apply {
                role = ROLE_TOOLBAR
                width = 360f
                height = 90f
                children = intArrayOf(1, 3, 5)
            }
            s.nodes[4] = row
            s.indexToolbar(row)
            s.roots = intArrayOf(4)
            for (id in listOf(1, 5)) {
                s.nodes[id] = SceneNode(id).apply {
                    parentId = 4
                    x = if (id == 1) 0f else 312f
                    y = 4f
                    width = 48f
                    height = 48f
                    flags = FLAG_PRESSABLE
                    role = ROLE_BUTTON
                    label = if (id == 1) "Return" else "Sort"
                    children = intArrayOf(id + 1)
                }
                s.nodes[id + 1] = SceneNode(id + 1).apply {
                    parentId = id
                    kind = KIND_IMAGE
                    width = 16f
                    height = 16f
                    textFlags = 16
                    flags = FLAG_AX_HIDDEN
                    imageUrl = "exact-vec:0,0,20,20,1:M2,2;L2,16;L16,16;Z"
                    textColor = -1
                }
            }
            s.nodes[3] = SceneNode(3).apply {
                parentId = 4
                role = ROLE_HEADING
                kind = KIND_TEXT
                x = 60f
                width = 200f
                height = 48f
                textFlags = 64
                textAlign = 1
                fontSize = 18f
                text = "Inventory"
            }
            val taps = mutableListOf<Int>()
            val press = NativePress(s, { page.hasWindowFocus() }, { action -> page.post { action() } }) { _, id, _ -> taps.add(id) }
            val group = NativeToolbars(page, s, press)
            fun sync() {
                group.sync()
                page.measure(View.MeasureSpec.makeMeasureSpec(360, View.MeasureSpec.EXACTLY),
                    View.MeasureSpec.makeMeasureSpec(640, View.MeasureSpec.EXACTLY))
                page.layout(0,0,360,640)
            }
            sync()
            val bar = page.getChildAt(0) as Toolbar
            val actions = bar.getChildAt(0) as FrameLayout
            assertEquals(3, actions.childCount)
            val back = actions.getChildAt(0) as ImageButton
            val item = actions.getChildAt(2) as ImageButton
            val title = actions.getChildAt(1) as TextView
            assertTrue(title.isAccessibilityHeading)
            assertTrue(title.layout.getLineLeft(0) in 0f..title.width.toFloat())
            assertEquals("Inventory", title.text.toString())
            assertEquals("Sort", item.contentDescription)
            assertTrue(s.nodes[5]!!.nativeControl)
            assertEquals(4, item.top)
            assertEquals(312, item.left)
            assertTrue(item.requestFocusFromTouch())
            val buttons = listOf(MotionEvent.BUTTON_PRIMARY, MotionEvent.BUTTON_SECONDARY, MotionEvent.BUTTON_STYLUS_PRIMARY)
            for (button in buttons) {
                val time = SystemClock.uptimeMillis()
                val stylus = button == MotionEvent.BUTTON_STYLUS_PRIMARY
                val pointer = MotionEvent.PointerProperties().apply {
                    id = 0
                    toolType = if (stylus) MotionEvent.TOOL_TYPE_STYLUS else MotionEvent.TOOL_TYPE_MOUSE
                }
                val coords = MotionEvent.PointerCoords().apply {
                    x = 24f
                    y = 24f
                }
                for (action in listOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_UP)) {
                    val source = if (stylus) InputDevice.SOURCE_STYLUS else InputDevice.SOURCE_MOUSE
                    val e = MotionEvent.obtain(time, time, action, 1, arrayOf(pointer), arrayOf(coords),
                        0, if (action == MotionEvent.ACTION_DOWN) button else 0, 1f, 1f, 0, 0, source, 0)
                    try { assertTrue(back.dispatchTouchEvent(e)) } finally { e.recycle() }
                }
                shadowOf(Looper.getMainLooper()).idle()
                val expected = if (button == MotionEvent.BUTTON_PRIMARY) listOf(1) else emptyList()
                assertEquals("button $button", expected, taps)
                taps.clear()
            }
            val graphic = item.drawable
            s.nodes.getValue(6).textColor = 0xff114488.toInt()
            sync()
            assertTrue(item.isFocused)
            assertSame(graphic, item.drawable)
            assertEquals(0xff114488.toInt(), item.imageTintList!!.defaultColor)
            item.dispatchKeyEvent(KeyEvent(KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_SPACE))
            group.preview(true)
            assertFalse(s.nodes.getValue(5).nativeControl)
            assertEquals(0f, bar.alpha)
            group.preview(false)
            item.dispatchKeyEvent(KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_SPACE))
            shadowOf(Looper.getMainLooper()).idle()
            assertTrue(taps.isEmpty())
            assertSame(item, actions.getChildAt(2))
            assertTrue(item.isFocused)
            assertTrue(s.nodes.getValue(5).nativeControl)
            for (code in listOf(KeyEvent.KEYCODE_SPACE, KeyEvent.KEYCODE_DPAD_CENTER,
                KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER)) {
                fun key(action: Int) = item.dispatchKeyEvent(KeyEvent(action,code))
                key(KeyEvent.ACTION_DOWN)
                assertTrue(back.performAccessibilityAction(AccessibilityNodeInfo.ACTION_CLICK,null))
                key(KeyEvent.ACTION_UP)
                shadowOf(Looper.getMainLooper()).idle()
                assertEquals("stale key $code",listOf(1),taps)
                key(KeyEvent.ACTION_DOWN)
                key(KeyEvent.ACTION_UP)
                shadowOf(Looper.getMainLooper()).idle()
                assertEquals("fresh key $code",listOf(1,5),taps)
                taps.clear()
            }
            fun touch(event: Int, x: Float = 28f, y: Float = 20f) {
                val t = SystemClock.uptimeMillis()
                val e = MotionEvent.obtain(t,t,event,x,y,0)
                try { page.dispatchTouchEvent(e) } finally { e.recycle() }
            }
            touch(MotionEvent.ACTION_DOWN)
            touch(MotionEvent.ACTION_UP)
            shadowOf(Looper.getMainLooper()).idle()
            assertEquals(listOf(1), taps)
            taps.clear()
            touch(MotionEvent.ACTION_DOWN)
            touch(MotionEvent.ACTION_UP,48f)
            shadowOf(Looper.getMainLooper()).idle()
            assertTrue("Released on adjacent target",taps.isEmpty())
            touch(MotionEvent.ACTION_DOWN)
            touch(MotionEvent.ACTION_MOVE,48f)
            touch(MotionEvent.ACTION_UP)
            shadowOf(Looper.getMainLooper()).idle()
            assertTrue("Moved outside and back",taps.isEmpty())
            touch(MotionEvent.ACTION_DOWN)
            touch(MotionEvent.ACTION_UP)
            touch(MotionEvent.ACTION_DOWN)
            touch(MotionEvent.ACTION_CANCEL)
            shadowOf(Looper.getMainLooper()).idle()
            assertEquals(listOf(1), taps)
            taps.clear()
            touch(MotionEvent.ACTION_DOWN)
            group.interrupt()
            press.interrupt()
            touch(MotionEvent.ACTION_UP)
            shadowOf(Looper.getMainLooper()).idle()
            assertTrue(taps.isEmpty())
            assertTrue(item.performAccessibilityAction(AccessibilityNodeInfo.ACTION_CLICK, null))
            s.nodes.getValue(5).label = "Undo"
            sync()
            shadowOf(Looper.getMainLooper()).idle()
            assertTrue("Caption changed after release", taps.isEmpty())
            assertEquals("Undo", item.contentDescription)
            assertTrue(item.performAccessibilityAction(AccessibilityNodeInfo.ACTION_CLICK, null))
            shadowOf(Looper.getMainLooper()).idle()
            assertEquals(listOf(5), taps)
            taps.clear()
            s.nodes[5]!!.inert = true
            sync()
            assertFalse(s.nodes[5]!!.nativeControl)
            assertSame(back, actions.getChildAt(0))
            item.performClick()
            shadowOf(Looper.getMainLooper()).idle()
            assertTrue(taps.isEmpty())
            s.nodes.getValue(1).generation++
            sync()
            assertTrue(s.nodes.getValue(1).nativeControl)
            assertNotSame(back, actions.getChildAt(actions.childCount - 1))
            val parent = SceneNode(7).apply {
                flags = FLAG_SCROLLS
                width = 360f
                height = 640f
                children = s.roots
            }
            s.nodes[7] = parent
            s.roots = intArrayOf(7)
            row.parentId = 7
            sync()
            assertSame(bar, page.getChildAt(0))
            parent.contentHeight = 1000f
            sync()
            assertEquals(0, page.childCount)
            assertFalse(s.nodes.getValue(1).nativeControl)
            parent.contentHeight = parent.height
            sync()
            assertTrue(s.nodes.getValue(1).nativeControl)

            val hits = mutableListOf<Int>()
            val canvas = View(activity)
            canvas.setOnTouchListener { _, e ->
                if (e.action == MotionEvent.ACTION_UP) {
                    hits.add(hitTestScene(s, 0, { s.transforms.visual(it, null) }, e.x, e.y).pressableId)
                }
                true
            }
            page.addView(canvas, 0)
            fun checkCanvasTap(x: Float, y: Float, id: Int) {
                touch(MotionEvent.ACTION_DOWN, x, y)
                touch(MotionEvent.ACTION_UP, x, y)
                shadowOf(Looper.getMainLooper()).idle()
                assertTrue(taps.isEmpty())
                assertEquals(listOf(id), hits)
                hits.clear()
            }

            parent.flags = 0
            for (target in listOf(row, parent)) {
                val rotation = ByteBuffer.allocate(45)
                    .putInt(0x45585446).put(2).putInt(0).putInt(1).putInt(target.id)
                    .put(ByteArray(20)).putFloat(180f).flip()
                assertTrue(s.transforms.applyTail(rotation, s))
                sync()
                assertEquals(1, page.childCount)
                assertFalse(s.nodes.getValue(1).nativeControl)
                checkCanvasTap(336f, target.height - 28f, 1)
                s.transforms.removeNode(target.id)
                sync()
                assertTrue(s.nodes.getValue(1).nativeControl)
            }

            val cover = SceneNode(8).apply {
                parentId = parent.id
                x = 24f
                width = 24f
                height = 52f
                bgColor = -1
                flags = FLAG_PRESSABLE
            }
            s.nodes[cover.id] = cover
            parent.children = intArrayOf(row.id, cover.id)
            sync()
            assertFalse(s.nodes.getValue(1).nativeControl)
            assertTrue(s.nodes.getValue(3).nativeControl)
            checkCanvasTap(12f, 20f, 1)
            checkCanvasTap(36f, 20f, cover.id)
            cover.x = 48f
            sync()
            assertTrue(s.nodes.getValue(1).nativeControl)
            page.removeView(canvas)
            row.role = ROLE_NONE
            s.indexToolbar(row)
            sync()
            assertFalse(s.nodes[1]!!.nativeControl)
            assertEquals(0,page.childCount)
        } finally {
            controller.pause().stop().destroy()
        }
    }
}
