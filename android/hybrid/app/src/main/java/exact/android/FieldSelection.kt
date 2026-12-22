package exact.android

private const val DARK_SCHEME_BIT = 1 shl 20

// A local palette change must not restart input or commit composing text.
internal val SceneNode.imeTraits: Int get() = fieldHints and DARK_SCHEME_BIT.inv()

internal fun SceneNode.fieldDark(windowDark: Boolean): Boolean =
    if (hasFieldHints) fieldHints and DARK_SCHEME_BIT != 0 else windowDark

internal fun selectionHighlight(platform: Int, tint: Int): Int =
    (platform and 0xff000000.toInt()) or (tint and 0x00ffffff)

internal fun SceneNode.selectionColor(theme: ExactThemeState): Int = when {
    !hasFieldHints -> 0
    fieldDark(false) -> theme.darkPrimary
    else -> theme.lightPrimary
}

// Resolve drawables lazily on focus. A plan without a palette keeps the platform originals.
internal fun ExactFieldHost.FieldBinding.syncSelectionTint(node: SceneNode, theme: ExactThemeState) {
    val tint = node.selectionColor(theme)
    if (tint == 0 || tint == selectionTint) return
    selectionTint = tint
    view.highlightColor = selectionHighlight(view.highlightColor, tint)
    view.textCursorDrawable?.mutate()?.let { it.setTint(tint); view.textCursorDrawable = it }
    view.textSelectHandle?.mutate()?.let { it.setTint(tint); view.setTextSelectHandle(it) }
    view.textSelectHandleLeft?.mutate()?.let { it.setTint(tint); view.setTextSelectHandleLeft(it) }
    view.textSelectHandleRight?.mutate()?.let { it.setTint(tint); view.setTextSelectHandleRight(it) }
}
