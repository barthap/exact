@file:Suppress("UNUSED_PARAMETER")
package exact.android

import java.nio.ByteBuffer

internal const val FIELD_LENGTH = false
internal typealias FieldLengthHints = Any
internal fun ByteBuffer.readLimitedField(tag: Int): FieldHints = error("No field limit linked")
internal fun Any.syncLength(hints: FieldHints?) {}
internal fun Any.finishLength() {}
internal fun Any.commitComposition() {}
