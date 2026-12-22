package exact.android

import android.text.Editable
import android.text.InputFilter
import android.text.Spanned
import android.view.inputmethod.BaseInputConnection
import android.widget.EditText
import java.nio.ByteBuffer

internal const val FIELD_LENGTH = true

internal open class FieldLengthHints {
    var maxLength = -1
}

internal fun ByteBuffer.hasLimit(): Boolean = when (get(position()).toInt()) {
    9, 11, 13, 14 -> true
    else -> false
}

internal fun ByteBuffer.readLimitedField(): FieldHints {
    val tag = get().toInt()
    val limit = int
    return readFieldHints(tag - 8).also { it.maxLength = limit }
}

internal fun ExactFieldHost.FieldBinding.syncLength(hints: FieldHints?) {
    val limit = hints?.maxLength ?: -1
    val current = view.filters.singleOrNull() as? FieldLimit
    if ((current?.max ?: -1) == limit) return
    view.filters = if (limit < 0) emptyArray() else arrayOf(FieldLimit(this, limit))
}

internal fun EditText.commitComposition() {
    clearComposingText()
    finishLength()
}

internal fun EditText.finishLength() {
    (filters.singleOrNull() as? FieldLimit)?.finish(text ?: return)
}

private class FieldLimit(
    private val binding: ExactFieldHost.FieldBinding,
    limit: Int,
) : InputFilter.LengthFilter(limit) {
    private var from = -1
    private var to = 0

    init {
        binding.view.text?.let {
            from = BaseInputConnection.getComposingSpanStart(it)
            to = BaseInputConnection.getComposingSpanEnd(it)
        }
    }

    override fun filter(
        source: CharSequence, start: Int, end: Int, dest: Spanned, dstart: Int, dend: Int,
    ): CharSequence? {
        from = -1
        if (binding.suppressWatch) return null
        if (source is android.text.Spannable && BaseInputConnection.getComposingSpanStart(source) >= 0) {
            from = dstart
            to = dstart + end - start
            return null
        }
        return super.filter(source, start, end, dest, dstart, dend)
    }

    // finishComposingText removes the span without replacing any text.
    fun finish(value: Editable) {
        val start = from
        if (start < 0 || BaseInputConnection.getComposingSpanStart(value) >= 0) return
        from = -1
        if (to !in start..value.length) return
        val kept = super.filter(value, start, to, value, start, to) ?: return
        value.delete(start + kept.length, to)
    }
}
