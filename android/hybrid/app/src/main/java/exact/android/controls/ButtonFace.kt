package exact.android

import kotlin.math.abs

private fun SceneNode.centeredIn(parent: SceneNode) =
    abs(shownX * 2 + shownWidth - parent.shownWidth) <= 1f &&
    abs(shownY * 2 + shownHeight - parent.shownHeight) <= 1f

// An authored face can have its own frame. Preserve the canvas path when one
// TextView cannot represent it, including symbols, multiline content and runs.
internal inline fun SceneState.plainButton(node: SceneNode, fits: (SceneNode) -> Boolean): SceneNode? {
    if (node.role != ROLE_BUTTON || node.isScrollable || !node.isPressable ||
        node.isDisabled || node.isPointerNone || node.inert || node.children.size != 1
    ) return null
    val child = nodes[node.children.single()] ?: return null
    val frame = if (child.kind == KIND_BOX) child else node
    if (frame !== node) {
        if (node.kind == KIND_BUTTON || child.role != 0 || child.isPressable || child.isScrollable ||
            child.isCovered || child.inert || child.isDialogRoot || child.isEditable || child.clipEnabled ||
            child.opacity != 1f || child.children.size != 1 || !child.centeredIn(node)
        ) return null
    }
    val label = if (frame === node) child else nodes[frame.children.single()] ?: return null
    if (label.kind != KIND_TEXT || label.children.isNotEmpty() || label.isPressable ||
        label.isEditable || label.isCovered || label.opacity != 1f || label.bgColor != 0 || label.text.isBlank() ||
        label.maxLines > 1 || '\n' in label.text || '\r' in label.text
    ) return null
    if (node.isFieldReadonly || label.isDialogRoot) return null
    if (node.kind == KIND_BUTTON) {
        if ((node.fieldHints?.traits ?: 0) != 0) return null
    } else if ((!label.singleLine && label.maxLines != 1 && !fits(label)) ||
        !label.centeredIn(frame)
    ) return null
    var parent = nodes[node.parentId]
    repeat(MAX_SCENE_DEPTH) {
        val ancestor = parent ?: return label
        if (ancestor.role == ROLE_TOOLBAR || ancestor.role == ROLE_TABLIST) return null
        parent = nodes[ancestor.parentId]
    }
    return null
}

// A quick second tap can land on the control that replaced the first one.
// Only consume completed taps. Preserve pans and repeats on the same action.
internal class ButtonTaps {
    private var previous: CanvasHitResult? = null
    private var name = ""
    private var until = -1L

    fun replaced(hit: CanvasHitResult, role: Int, caption: String, down: Long, expires: Long, slop: Float): Boolean {
        val last = previous
        if (last != null && down <= until &&
            (last.pressableId != hit.pressableId || last.pressableGen != hit.pressableGen ||
                name != caption || role == ROLE_CHECKBOX)
        ) {
            val moved = ExactCanvasView.exceededTouchSlop(
                hit.pressableTouchX - last.pressableTouchX, hit.pressableTouchY - last.pressableTouchY, slop,
            )
            if (!moved || hit.pressableTouchX in last.pressableX..last.pressableX + last.pressableW &&
                hit.pressableTouchY in last.pressableY..last.pressableY + last.pressableH
            ) {
                until = expires
                return true
            }
        }
        name = caption
        previous = hit.takeIf { role == ROLE_BUTTON || role == ROLE_CHECKBOX || role == ROLE_SWITCH }
        until = expires
        return false
    }
}
