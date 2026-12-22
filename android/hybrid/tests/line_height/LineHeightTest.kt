package exact.android

import android.app.Activity
import android.app.Instrumentation
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import android.util.TypedValue
import android.view.View.MeasureSpec
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.ceil
import kotlin.math.roundToInt

class LineHeightTest : Instrumentation() {
    override fun onCreate(arguments: Bundle?) {
        Native.ensureLoaded()
        val plan = context.assets.open("height.plan").use { it.readBytes() }
        val fonts = ExactFontRegistry(context.assets)
        val failures = mutableListOf<String>()
        for (density in listOf(1f, 1.5f, 2f, 2.625f, 2.75f, 2.875f, 3f, 3.5f, 4f)) {
            normalLines(density, fonts, failures)
            for (registry in listOf(fonts, null)) {
                val measurer = PlanTextMeasurer(density, registry, null)
                if (registry != null) {
                    val out = FloatArray(3)
                    for (height in listOf(0f, 48f, 40f)) {
                        measurer.measure("One two three", 32f, 400, 8, false, height, 0f, false, 300f, 0, out)
                        val expected = if (height == 0f) 48f else height
                        if (out[1] != expected) failures.add("density=$density single line ${out[1]}, expected=$expected")
                    }
                }
                val draw = CanvasPrimitives(density, measurer, ExactVectorRenderer(context.assets), ExactThemeState())
                val scene = measure(plan, measurer)
                val nodes = scene.nodes.values.filter { it.kind == KIND_FIELD || it.kind == KIND_TEXT && it.width > 0 }
                check(nodes.size == 30)
                var ellipses = 0
                for (node in nodes) {
                    val paint = measurer.drawPaintFor(node, if (node.hasTextColor) node.textColor else Color.BLACK)
                    val metrics = paint.fontMetricsInt
                    val natural = metrics.descent - metrics.ascent
                    val gap = metrics.leading
                    check((gap > 0) == (registry != null && node.fontFamily == 8))
                    val frame = (node.height * density).roundToInt()
                    val width = node.width * density
                    if (node.children.isNotEmpty() && node.kind == KIND_TEXT) {
                        check(node.singleLine && node.ellipsize)
                        draw.drawParagraph(Canvas(), scene, node, width, Color.BLACK)
                        val layout = checkNotNull(node.cachedLayout)
                        val visible = measurer.paintFor(32f, 400, 9, false, false, 0f).fontMetricsInt
                        check(layout.getEllipsisCount(0) > 0)
                        if (registry != null && (frame != layout.height || frame != visible.descent - visible.ascent ||
                            layout.getLineBaseline(0) != -visible.ascent)) {
                            failures.add("ellipsis $density id ${node.id} frame $frame layout ${layout.height}/${layout.getLineBaseline(0)}")
                        }
                        ellipses++
                        continue
                    }
                    val normal = gap > 0 && node.lineHeight == 0f
                    val pitch = when {
                        node.lineHeight > 0f -> (node.lineHeight * density).roundToInt()
                        gap > 0 -> (node.fontSize * 1.5f * density).roundToInt()
                        else -> natural
                    }
                    val tight = pitch < natural
                    val lines = node.text.count { it == ' ' || it == '\n' } + 1
                    if (registry != null && lines == 11 && density == 2f) check(natural == 36 && gap == 0)
                    val field = node.kind == KIND_FIELD
                    val layout = if (field) {
                        editorLayout(node, paint, density, width.roundToInt(), frame, failures)
                    } else {
                        checkLabel(draw, measurer, node, paint, density, frame, tight, failures)
                        checkNotNull(node.cachedLayout)
                    }
                    if (normal) {
                        val (_, height, baseline) = if (node.fontSize == 14f) Triple(14, 21, 15)
                            else normalMetrics.single { it.first.toFloat() == node.fontSize }
                        val baselines = List(layout.lineCount) { layout.getLineBaseline(it) }
                        val expected = MutableList(lines) { ((height * it + baseline) * density).roundToInt() }
                        val last = layout.getLineForOffset(node.text.length)
                        val expectedHeight = if (field && (node.text.isEmpty() || node.text.endsWith('\n'))) {
                            val (bottom, lastBaseline) = caretLine(node.text, paint, density)
                            expected[lines - 1] = lastBaseline
                            bottom
                        } else (height * lines * density).roundToInt()
                        if (frame != expectedHeight || frame != layout.height ||
                            baselines != expected || last != lines - 1 || layout.getLineBottom(last) != frame ||
                            layout.getLineTop(last) != (last * height * density).roundToInt()) {
                            failures.add("density=$density size=${node.fontSize} length=${node.text.length} " +
                                "height=$frame expected=$expectedHeight layout=${layout.height} baselines=$baselines expected=$expected")
                        }
                        continue
                    }
                    val advance = if (tight && !field) pitch - gap else pitch
                    val correctPitch = (1 until layout.lineCount).all { i ->
                        layout.getLineBaseline(i) - layout.getLineBaseline(i - 1) == advance
                    }
                    val heightDp = when {
                        node.lineHeight > 0f -> lines * node.lineHeight
                        lines == 1 -> (paint.descent() - paint.ascent()) / density
                        else -> lines * pitch / density
                    }
                    val requested = (ceil(heightDp) * density).roundToInt()
                    val expected = if (tight) requested else maxOf(requested, layout.height)
                    if (!correctPitch || layout.lineCount != lines || frame != expected) {
                        failures.add("density=$density gap=$gap kind=${node.kind} lineHeight=${node.lineHeight} " +
                            "lines=${layout.lineCount} pitch=$advance frame=$frame expected=$expected layout=${layout.height}")
                    }
                }
                check(ellipses == 2)
            }
        }
        val code = if (failures.isEmpty()) Activity.RESULT_OK else Activity.RESULT_CANCELED
        finish(code, Bundle().apply { putString("result", failures.joinToString("\n").ifEmpty { "passed" }) })
    }

    private val normalMetrics = listOf(Triple(13, 20, 14), Triple(16, 25, 18), Triple(32, 48, 35), Triple(48, 72, 52))

    private fun normalLines(density: Float, fonts: ExactFontRegistry, failures: MutableList<String>) {
        val measurer = PlanTextMeasurer(density, fonts, null)
        val draw = CanvasPrimitives(density, measurer, ExactVectorRenderer(context.assets), ExactThemeState())
        val out = FloatArray(3)
        for ((size, pitch, baseline) in normalMetrics) {
            val width = (size * density).roundToInt()
            val trailing = "H\n"
            val paint = measurer.paintFor(size.toFloat(), 400, 8, false, false, 0f)
            measurer.measure(trailing, size.toFloat(), 400, 8, false, 0f, 0f, false, size.toFloat(), 0, out)
            val last = measurer.layout(trailing, paint, width, 0f, 0)
            if (out[1] != 2f * pitch || last.height != (2 * pitch * density).roundToInt() ||
                last.getLineBaseline(1) != ((pitch + baseline) * density).roundToInt()) {
                failures.add("trailing $density size $size measured ${out.toList()} layout ${last.height}")
            }
            for (limit in listOf(0, 2)) {
                val node = SceneNode(1).apply {
                    text = if (limit == 0) "H H H H" else "H H H"
                    fontSize = size.toFloat()
                    fontFamily = 8
                    maxLines = limit
                    textFlags = 128
                }
                measurer.measure(node.text, node.fontSize, 400, 8, false, 0f, 0f, false, node.fontSize, limit, out)
                val lines = if (limit == 0) 4 else 2
                val bitmap = Bitmap.createBitmap(width, (lines * pitch * density).roundToInt(), Bitmap.Config.ARGB_8888)
                draw.drawTextFast(Canvas(bitmap), node, width.toFloat(), Color.BLACK)
                val layout = checkNotNull(node.cachedLayout)
                if (out[1] != (lines * pitch).toFloat() || out[2] != baseline.toFloat() ||
                    layout.height != bitmap.height || layout.lineCount != lines || (0 until lines).any {
                        layout.getLineBaseline(it) != ((it * pitch + baseline) * density).roundToInt()
                    }) {
                    failures.add("wrapped $density size $size limit $limit measured ${out.toList()} layout ${layout.height}")
                }
                bitmap.recycle()
            }
            for (families in listOf(listOf(8), listOf(8, 9), listOf(9, 8))) {
                val scene = SceneState()
                val row = SceneNode(1).apply {
                    fontFamily = families.first()
                    fontSize = size.toFloat()
                    kind = KIND_TEXT
                    text = "H".repeat(families.size)
                }
                val bitmap = Bitmap.createBitmap(2 * width, (pitch * density).roundToInt(), Bitmap.Config.ARGB_8888)
                if (families.size == 1) {
                    measurer.measure(row.text, row.fontSize, 400, 8, false, 0f, 0f, false, 200f, 0, out)
                    draw.drawTextFast(Canvas(bitmap), row, bitmap.width.toFloat(), Color.BLACK)
                } else {
                    val runs = ByteBuffer.allocate(36).order(ByteOrder.LITTLE_ENDIAN)
                    row.children = intArrayOf(2, 3)
                    for ((index, family) in families.withIndex()) {
                        runs.putInt(index + 1).putFloat(row.fontSize).putShort(400).putShort(family.toShort())
                            .put(0).put(0).putFloat(0f)
                        scene.nodes[index + 2] = SceneNode(index + 2).apply {
                            fontSize = row.fontSize
                            fontFamily = family
                            kind = KIND_TEXT
                            text = "H"
                        }
                    }
                    measurer.measureRuns(row.text, row.fontSize, 400, row.fontFamily, false, 0f, 0f, false, 200f, 0, out, runs.array())
                    draw.drawParagraph(Canvas(bitmap), scene, row, bitmap.width.toFloat(), Color.BLACK)
                    val split = FloatArray(3)
                    val zero = measurer.paintFor(row.fontSize, 400, 9, false, false, 0f).fontMetricsInt
                    val gapFree = zero.descent - zero.ascent
                    val first = families.first() == 8
                    val expectedBaseline = if (first) (baseline * density).roundToInt() else -zero.ascent
                    runs.putInt(0, 2)
                    for (limit in listOf(0, 1)) {
                        val pair = if (limit == 0) "H H" else "HHHHHH"
                        runs.putInt(18, pair.length)
                        val offer = if (limit == 0) row.fontSize else row.fontSize * 1.8f
                        measurer.measureRuns(pair, row.fontSize, 400, row.fontFamily, false, 0f, 0f, false,
                            offer, limit, split, runs.array())
                        val height = when {
                            limit == 0 -> bitmap.height + gapFree
                            first -> bitmap.height
                            else -> gapFree
                        }
                        scene.nodes.getValue(2).text = pair.take(2)
                        scene.nodes.getValue(3).text = pair.drop(2)
                        row.maxLines = limit
                        row.textFlags = if (limit == 0) 0 else 192
                        draw.drawParagraph(Canvas(), scene, row, offer * density, Color.BLACK)
                        val layout = checkNotNull(row.cachedLayout)
                        if ((split[1] * density).roundToInt() != height || layout.height != height ||
                            (split[2] * density).roundToInt() != expectedBaseline || layout.getLineBaseline(0) != expectedBaseline) {
                            failures.add("split $density size $size order $families limit $limit " +
                                "measured ${split.toList()} layout ${layout.height} expected $height/$expectedBaseline")
                        }
                    }
                    val text = "HH HH HH HH"
                    val mixed = ByteBuffer.allocate(8 * 18).order(ByteOrder.LITTLE_ENDIAN)
                    for (i in 0 until 8) {
                        val end = minOf(text.length, i / 2 * 3 + if (i % 2 == 0) 1 else 3)
                        mixed.putInt(end).putFloat(row.fontSize).putShort(400).putShort(families[i % 2].toShort())
                            .put(0).put(0).putFloat(0f)
                    }
                    val wrapped = FloatArray(3)
                    measurer.measureRuns(text, row.fontSize, 400, row.fontFamily, false, 0f, 0f, false,
                        size * 2f, 0, wrapped, mixed.array())
                    if (wrapped[1] != 4f * pitch || wrapped[2] != baseline.toFloat()) {
                        failures.add("mixed wrapped $density size $size order $families measured ${wrapped.toList()}")
                    }
                }
                val advance = measurer.paintFor(row.fontSize, 400, 8, false, false, 0f).measureText("H")
                for (i in families.indices) {
                    val x = ((i + 0.5f) * advance).roundToInt()
                    val ink = (0 until bitmap.height).lastOrNull { y ->
                        (x - (advance / 2).toInt() until x + (advance / 2).toInt()).any {
                            Color.alpha(bitmap.getPixel(it, y)) >= 128
                        }
                    }?.plus(1) ?: 0
                    if (out[1] != pitch.toFloat() || out[2] != baseline.toFloat() ||
                        kotlin.math.abs(ink - (baseline * density).roundToInt()) > 1) {
                        failures.add("density $density size $size families $families run $i measured ${out.toList()} ink $ink")
                    }
                }
                bitmap.recycle()
            }
        }
    }

    private fun checkLabel(
        draw: CanvasPrimitives, measurer: TextMeasurer, node: SceneNode, paint: TextPaint,
        density: Float, frame: Int, tight: Boolean, failures: MutableList<String>,
    ) {
        val width = node.width * density
        val w = ceil(width).toInt()
        val pitch = (node.lineHeight * density).roundToInt()
        val bitmap = Bitmap.createBitmap(w, frame + pitch, Bitmap.Config.ARGB_8888)
        draw.drawTextFast(Canvas(bitmap), node, width, Color.BLACK)
        if (tight) {
            val reference = tightLabel(node, paint, density, w, bitmap.height)
            if (!bitmap.sameAs(reference)) failures.add("tight label at $density with pitch $pitch changed")
            reference.recycle()
        }
        if (node.lineHeight == 1f && density == 2.625f) {
            val out = FloatArray(3)
            measurer.measure(node.text, 13f, 400, node.fontFamily, false, 1f, 0f, false, 46f, 0, out)
            val pixels = IntArray(w * frame)
            bitmap.getPixels(pixels, 0, w, 0, 0, w, frame)
            if (out[2] != 2f || pixels.none { it != 0 }) failures.add("missing tight label or wrong baseline")
        }
        if (paint.fontMetricsInt.leading > 0 && node.lineHeight == 20f && (density == 2.625f || density == 2.875f)) {
            val below = IntArray(w * pitch)
            bitmap.getPixels(below, 0, w, 0, frame, w, pitch)
            if (below.any { Color.alpha(it) >= 128 }) failures.add("ink below frame at $density")
        }
        bitmap.recycle()
    }

    private fun tightLabel(node: SceneNode, paint: TextPaint, density: Float, width: Int, height: Int): Bitmap {
        val target = node.lineHeight * density
        val add = target.roundToInt() - paint.getFontMetricsInt(null)
        val layout = StaticLayout.Builder.obtain(node.text, 0, node.text.length, paint, width)
            .setIncludePad(false).setLineSpacing(add.toFloat(), 1f).build()
        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        canvas.translate(0f, (target - (paint.descent() - paint.ascent())) / 2f)
        layout.draw(canvas)
        return bitmap
    }

    private fun measure(plan: ByteArray, measurer: TextMeasurer): SceneState {
        val handle = Native.createWithKept(plan, null, 390f, 5000f, 16f, 0f, 0f, 0f, 0f, measurer)
        check(handle != 0L)
        try {
            return SceneState().apply { applyDelta(checkNotNull(Native.takeDelta(handle))) }
        } finally {
            Native.destroy(handle)
        }
    }

    private fun caretLine(value: CharSequence, paint: TextPaint, density: Float): Pair<Int, Int> {
        val (_, pitch, baseline) = normalMetrics.single { it.first * density == paint.textSize }
        val row = value.count { it == '\n' }
        if (Build.VERSION.SDK_INT < 35 && (value.isEmpty() || value.last() == '\n')) {
            val top = (row * pitch * density).roundToInt()
            val metrics = paint.fontMetricsInt
            return top + metrics.descent - metrics.ascent to top - metrics.ascent
        }
        return ((row + 1) * pitch * density).roundToInt() to ((row * pitch + baseline) * density).roundToInt()
    }

    private fun editorLayout(
        node: SceneNode, paint: TextPaint, density: Float, width: Int, height: Int, failures: MutableList<String>,
    ): Layout {
        val edit = GrowingEditText(targetContext)
        edit.layoutParams = android.view.ViewGroup.LayoutParams(width, height)
        edit.setSingleLine(false)
        edit.background = null
        edit.setPadding(0, 0, 0, 0)
        edit.setTextSize(TypedValue.COMPLEX_UNIT_PX, paint.textSize)
        edit.typeface = paint.typeface
        syncGrowingField(node, edit, density)
        check(edit.contentSized)
        if (node.text.endsWith('\n')) {
            check(textareaLineLimit(edit, height, node.text) == Int.MAX_VALUE)
        }
        edit.setText(node.text)
        fun place(frame: Int): Layout {
            edit.maxLines = textareaLineLimit(edit, frame)
            edit.measure(
                MeasureSpec.makeMeasureSpec(width, MeasureSpec.EXACTLY),
                MeasureSpec.makeMeasureSpec(frame, MeasureSpec.EXACTLY),
            )
            edit.layout(0, 0, width, frame)
            return checkNotNull(edit.layout)
        }
        if (node.text.isEmpty() && paint.fontMetrics.leading > 0f) {
            val initial = place(height)
            val (_, first) = caretLine(node.text, paint, density)
            if (initial.height != height || initial.getLineBaseline(0) != first) {
                failures.add("empty $density size ${node.fontSize} frame $height layout ${initial.height}")
            }
            val value = checkNotNull(edit.text)
            for (insert in listOf("H", "\n", "\n", "H")) {
                value.append(insert)
                val row = value.count { it == '\n' }
                val (frame, baseline) = caretLine(value, paint, density)
                val layout = place(frame)
                if (layout.height != frame || layout.getLineBaseline(row) != baseline || edit.allowVerticalScroll) {
                    failures.add("edit $density size ${node.fontSize} length ${value.length} frame $frame layout ${layout.height}")
                }
            }
            value.clear()
            check(edit.text.isNullOrEmpty())
        }
        val layout = place(height)
        val visible = height - edit.extendedPaddingTop - edit.extendedPaddingBottom
        if (visible != height || edit.allowVerticalScroll) {
            failures.add("density=$density frame=$height lineHeight=${edit.lineHeight} " +
                "lines=${layout.lineCount} layout=${layout.height} visible=$visible scroll=${edit.allowVerticalScroll}")
        }
        return layout
    }
}
