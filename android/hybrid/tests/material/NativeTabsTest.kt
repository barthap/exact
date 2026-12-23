package exact.android

import android.app.Activity
import android.graphics.Insets
import android.os.Build
import android.os.Looper
import android.os.SystemClock
import android.view.KeyEvent
import android.view.View
import android.view.View.MeasureSpec
import android.view.WindowInsets
import android.widget.EditText
import android.widget.FrameLayout
import com.google.android.material.bottomnavigation.BottomNavigationView
import org.junit.After
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 36, 37], manifest = Config.NONE, qualifiers = "w393dp-h820dp-mdpi")
class NativeTabsTest {
    private val controller = Robolectric.buildActivity(Activity::class.java).setup()
    private val activity = controller.get()
    private val page = FrameLayout(activity)
    private val draft = EditText(activity)
    private val scene = SceneState()
    private val sent = mutableListOf<Int>()
    private val posted = ArrayDeque<() -> Unit>()
    private val press = NativePress(scene, { true }, posted::addLast) { _, id, _ -> sent.add(id) }
    private val root = ExactControls(page, scene, press)
    private val samples = mutableListOf<WindowSample>()
    private val row = SceneNode(1).apply {
        role = ROLE_TABLIST
        children = intArrayOf(10, 20, 30)
    }

    init {
        page.addView(draft)
        activity.setContentView(root)
        controller.windowFocusChanged(true)
        draft.setText("Sample")
        draft.requestFocus()
        draft.setSelection(2, 4)
        shadowOf(Looper.getMainLooper()).idle()
        ExactWindowInsets(activity, 1f, samples::add).attach(page)
        scene.nodes[1] = row
        scene.roots = intArrayOf(1)
        for ((i, id) in row.children.withIndex()) {
            scene.nodes[id] = SceneNode(id).apply {
                role = ROLE_TAB
                parentId = 1
                flags = FLAG_PRESSABLE or if (i == 0) FLAG_AX_SELECTED else 0
                label = listOf("Today", "Week", "Month")[i]
                children = intArrayOf(id + 1)
            }
            scene.nodes[id + 1] = SceneNode(id + 1).apply {
                parentId = id
                kind = KIND_IMAGE
                imageUrl = "exact-vec:0,0,10,10,1:M0,0;L8,0;L8,8;Z;"
            }
        }
    }

    @After fun finish() { controller.pause().stop().destroy() }

    @Suppress("DEPRECATION")
    private fun layout(keyboard: Int, width: Int = 393, height: Int = 820) {
        val builder = WindowInsets.Builder()
        if (Build.VERSION.SDK_INT >= 30) {
            builder.setInsets(WindowInsets.Type.statusBars(), Insets.of(0, 24, 0, 0))
            builder.setInsets(WindowInsets.Type.navigationBars(), Insets.of(0, 0, 0, 24))
            builder.setInsets(WindowInsets.Type.ime(), Insets.of(0, 0, 0, keyboard))
            builder.setVisible(WindowInsets.Type.ime(), keyboard > 0)
        } else builder.setSystemWindowInsets(Insets.of(0, 24, 0, maxOf(24, keyboard)))
        root.dispatchApplyWindowInsets(builder.build())
        fun fixed(n: Int) = MeasureSpec.makeMeasureSpec(n, MeasureSpec.EXACTLY)
        root.measure(fixed(width), fixed(height))
        root.layout(0, 0, width, height)
        page.viewTreeObserver.dispatchOnPreDraw()
    }

    @Test fun onlyTheProjectedRowMovesToMaterial() {
        root.sync()
        check(!row.nativeControl && root.childCount == 1)
        scene.tabBar = row.id
        root.sync()
        layout(0)
        val bar = root.getChildAt(1) as BottomNavigationView
        check(row.nativeControl && page.bottom == bar.top && bar.bottom == root.height)
        check(bar.selectedItemId == 10 && bar.menu.getItem(0).icon != null)
        val next = bar.findViewById<View>(20)
        check(next.createAccessibilityNodeInfo().contentDescription == "Week")
        check(next.requestFocusFromTouch())
        next.performClick()
        posted.removeFirst()()
        check(sent == listOf(20) && bar.selectedItemId == 10)
        next.performClick()
        bar.findViewById<View>(30).performClick()
        scene.nodes.getValue(10).flags = FLAG_PRESSABLE
        scene.nodes.getValue(20).flags = FLAG_PRESSABLE or FLAG_AX_SELECTED
        root.sync()
        check(root.getChildAt(1) === bar && next.hasFocus())
        check(bar.selectedItemId == 20 && next.isSelected)
        while (posted.isNotEmpty()) posted.removeFirst()()
        check(sent == listOf(20, 30))
        next.performClick()
        posted.removeFirst()()
        check(sent == listOf(20, 30, 20))
        scene.tabBar = 0
        root.sync()
        next.performClick()
        check(!row.nativeControl && root.childCount == 1 && posted.isEmpty() && sent == listOf(20, 30, 20))
    }

    @Test fun anAccessibilityClickSupersedesAHeldKeyOnAnotherTab() {
        scene.tabBar = row.id
        root.sync()
        layout(0)
        val bar = root.getChildAt(1) as BottomNavigationView
        check(bar.findViewById<View>(20).requestFocusFromTouch())
        SystemClock.sleep(2)
        val start = SystemClock.uptimeMillis()
        fun key(action: Int) = root.dispatchKeyEvent(
            KeyEvent(start, SystemClock.uptimeMillis(), action, KeyEvent.KEYCODE_ENTER, 0)
        )
        check(key(KeyEvent.ACTION_DOWN))
        check(bar.findViewById<View>(30).performAccessibilityAction(
            android.view.accessibility.AccessibilityNodeInfo.ACTION_CLICK, null))
        key(KeyEvent.ACTION_UP)
        shadowOf(Looper.getMainLooper()).idle()
        check(posted.size == 1)
        posted.removeFirst()()
        check(sent == listOf(30)) { "Expected only the spoken tab, got $sent" }
    }

    @Test fun lastRowMeetsTheBarOrKeyboardAfterRotation() {
        scene.tabBar = row.id
        row.height = 56f
        root.sync()
        val bar = root.getChildAt(1) as BottomNavigationView
        for (slot in listOf(0, 56, 0)) {
            row.flags = FLAG_TAB_BAR or if (slot > 0) FLAG_TAB_SLOT else 0
            root.sync()
            for ((w, h, ime) in listOf(Triple(393, 820, 0), Triple(393, 820, 328),
                                      Triple(820, 393, 194), Triple(820, 393, 0))) {
                layout(ime, w, h)
                check(root.childCount == 2 && root.getChildAt(1) === bar && bar.bottom == h)
                val window = samples.last()
                val last = window.height - maxOf(window.bottom, window.keyboard) - slot
                check(last == minOf(bar.top, h - ime).toFloat()) { "Last row ends at $last with $slot reserved, $window" }
            }
        }
    }

    @Test fun theKeyboardAndPageResizeInOneSample() {
        scene.tabBar = row.id
        root.sync()
        val bar = root.getChildAt(1)
        bar.layoutParams = bar.layoutParams.apply { height = 62 }
        layout(328)
        fun WindowSample.usable() = height - top - maxOf(bottom, keyboard)
        check(page.height == 758 && samples.last().usable() == 468f) { samples.toString() }
        samples.clear()
        scene.tabBar = 0
        root.sync()
        layout(328)
        check(samples.map { it.usable() } == listOf(468f)) { samples.toString() }
        check(draft.isFocused && draft.selectionStart == 2 && draft.selectionEnd == 4)
    }
}
