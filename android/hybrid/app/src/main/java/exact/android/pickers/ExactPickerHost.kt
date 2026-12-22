package exact.android

import android.app.Activity
import android.app.DatePickerDialog
import android.view.ContextThemeWrapper
import android.view.View
import android.widget.PopupMenu
import java.nio.ByteBuffer
import java.time.DateTimeException
import java.time.LocalDate
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale
import kotlin.math.roundToInt

internal const val NATIVE_PICKERS = true

internal sealed interface Picker
internal data class Select(val raw: String, val label: String) : Picker
internal data class Option(
    val id: Int,
    val generation: Int,
    val title: String,
    val value: String,
    val enabled: Boolean,
)

private val SceneNode.optionValue get() = label.ifEmpty { text }

private fun SceneState.options(id: Int) = nodes.getValue(id).readingChildren.map { child ->
    val item = nodes.getValue(child)
    Option(child, item.generation, item.text, item.optionValue, !item.isDisabled && !item.inert)
}

open class ExactPickerHost {
    internal val pickers = HashMap<Int, Picker>()
    internal var activePicker: PickerRequest? = null

    internal fun clearPickers() = pickers.clear()
    internal fun removePicker(id: Int) { pickers.remove(id) }

    internal fun readPicker(node: SceneNode, buf: ByteBuffer, tag: Int) {
        check(node.kind == KIND_BUTTON)
        if (tag == 8) {
            pickers[node.id] = Select(node.text, node.label)
            return
        }
        fun bound() = buf.int.takeUnless { it == Int.MIN_VALUE }?.let { LocalDate.ofEpochDay(it.toLong()) }
        val picker = PickerValue(node.text, bound(), bound())
        pickers[node.id] = picker
        node.text = picker.caption(Locale.getDefault()) ?: node.placeholder.ifEmpty { "—" }
        if (node.label.isNotEmpty()) node.label = "${node.label}, ${node.text}"
    }

    internal fun dismissPicker() {
        val current = activePicker ?: return
        activePicker = null
        current.dismiss?.invoke()
    }
}

// An option may be renamed without a change to the select's value.
internal fun SceneState.reconcilePicker() {
    for ((id, picker) in pickers) {
        if (picker !is Select) continue
        val node = nodes.getValue(id)
        val match = node.readingChildren.firstOrNull { nodes.getValue(it).optionValue == picker.raw }
        val title = match?.let { nodes.getValue(it).text } ?: picker.raw
        if (node.text != title) {
            node.text = title
            node.renderDirty = true
            markEnclosingRowDirty(id)
        }
        node.label = when {
            picker.label.isEmpty() -> title
            title.isEmpty() || title == picker.label -> picker.label
            else -> "${picker.label}, $title"
        }
    }
    if (activePicker?.live?.invoke() == false) dismissPicker()
}

internal data class PickerValue(val raw: String, val min: LocalDate?, val max: LocalDate?) : Picker {
    // Match the engine's rule for a maximum earlier than the minimum.
    private val upper = max?.takeIf { min == null || it >= min }
    private val parsed = try {
        if (raw.length == 10) LocalDate.parse(raw).takeIf { it.year > 0 } else null
    } catch (_: DateTimeException) {
        null
    }

    fun day(today: LocalDate): LocalDate = (parsed ?: today).coerceIn(min, upper)

    // A changed bound constrains the dialog, but only a commit changes the caption.
    fun caption(locale: Locale): String? = parsed?.let {
        DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM).withLocale(locale).format(it)
    }

    fun dateResult(year: Int, month: Int, day: Int): String? {
        val value = try {
            LocalDate.of(year, month + 1, day)
        } catch (_: DateTimeException) {
            return null
        }
        return value.takeIf { it.year in 1..9999 && it == it.coerceIn(min, upper) }?.toString()
    }

    fun dateDialog(activity: Activity, theme: Int, commit: (String) -> Unit): DatePickerDialog {
        val start = day(LocalDate.now())
        val dialog = DatePickerDialog(
            activity, theme, { _, y, m, d -> dateResult(y, m, d)?.let(commit) },
            start.year, start.monthValue - 1, start.dayOfMonth,
        )
        val picker = dialog.datePicker
        val zone = ZoneId.systemDefault()
        // Expand the platform range before narrowing either end. Bounds are local days.
        val first = (min ?: start).atStartOfDay(zone).toInstant().toEpochMilli()
        val last = (upper ?: start).atStartOfDay(zone).toInstant().toEpochMilli()
        if (first < picker.minDate) picker.minDate = first
        if (upper != null || last > picker.maxDate) picker.maxDate = last
        if (min != null) picker.minDate = first
        dialog.updateDate(start.year, start.monthValue - 1, start.dayOfMonth)
        return dialog
    }
}

internal class PickerRequest(val value: Picker, val choices: List<Option>, val live: () -> Boolean) {
    var dismiss: (() -> Unit)? = null
}

internal fun SceneState.beginPicker(id: Int, gen: Int, root: Int = 0): PickerRequest? {
    val value = pickers[id] ?: return null
    val sceneGeneration = generation
    val choices = if (value is Select) options(id) else emptyList()
    if (value is Select && choices.none { it.enabled }) return null
    val request = PickerRequest(value, choices) {
        val node = nodes[id]
        generation == sceneGeneration && node != null && isCanvasTargetLive(this, id, gen, root) &&
            !node.isDisabled && !node.isFieldReadonly && node.isPressable && !node.isPointerNone &&
            pickers[id] == value &&
            (value !is Select || choices == options(id))
    }
    if (!request.live()) return null
    dismissPicker()
    activePicker = request
    return request
}

internal fun SceneState.showPicker(
    activity: Activity,
    id: Int,
    generation: Int,
    dark: Boolean,
    canvas: ExactCanvasView,
    commit: (String) -> Unit,
): Boolean {
    val request = beginPicker(id, generation, canvas.renderRootOverride) ?: return id in pickers
    val theme = if (dark) {
        android.R.style.Theme_DeviceDefault_Dialog_Alert
    } else {
        android.R.style.Theme_DeviceDefault_Light_Dialog_Alert
    }
    fun accept(value: String) {
        if (activePicker === request && request.live() && !activity.isDestroyed && !activity.isFinishing) {
            activePicker = null
            commit(value)
        }
    }
    val value = request.value
    if (value is Select) {
        val node = nodes.getValue(id)
        val place = FieldPlacement()
        val scale = canvas.resources.displayMetrics.density
        if (!canvas.isAttachedToWindow ||
            !place.resolve(this, node, canvas.renderRootOverride, scale) ||
            place.left >= place.right || place.top >= place.bottom
        ) {
            dismissPicker()
            return true
        }
        // Give PopupMenu an attached anchor in the same window as the virtual button.
        val anchor = View(canvas.context)
        anchor.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
        canvas.addView(anchor)
        anchor.layout(
            ((place.x + place.left) * scale).roundToInt(), ((place.y + place.top) * scale).roundToInt(),
            ((place.x + place.right) * scale).roundToInt(), ((place.y + place.bottom) * scale).roundToInt(),
        )
        val popup = PopupMenu(ContextThemeWrapper(activity, theme), anchor)
        request.choices.forEachIndexed { index, option ->
            popup.menu.add(0, index, index, option.title).isEnabled = option.enabled
        }
        popup.menu.setGroupCheckable(0, true, true)
        val selected = request.choices.indexOfFirst { it.value == value.raw }
        if (selected >= 0) popup.menu.getItem(selected).isChecked = true
        popup.setOnMenuItemClickListener { item ->
            val option = request.choices[item.itemId]
            if (option.enabled) accept(option.value)
            true
        }
        request.dismiss = popup::dismiss
        popup.setOnDismissListener {
            canvas.removeView(anchor)
            if (activePicker === request) activePicker = null
        }
        popup.show()
        return true
    }
    val dialog = (value as PickerValue).dateDialog(activity, theme, ::accept)
    request.dismiss = dialog::dismiss
    dialog.setOnDismissListener { if (activePicker === request) activePicker = null }
    dialog.show()
    return true
}
