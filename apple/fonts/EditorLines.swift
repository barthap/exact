import UIKit

@MainActor
func applyEditorLineMetrics(
  _ editor: UITextView, _ font: UIFont, _ height: CGFloat?, normal: Bool = false
) {
  // A normal paragraph already includes the gap. Keep its baseline offset for the caret and ink.
  editor.textLayoutManager?.usesFontLeading = !normal
  var attributes = lineAttributes(font, height, editor.textAlignment)
  attributes.removeValue(forKey: .font)
  let range = NSRange(location: 0, length: editor.textStorage.length)
  if !normal {
    attributes.removeValue(forKey: .baselineOffset)
    editor.textStorage.removeAttribute(.baselineOffset, range: range)
    editor.typingAttributes.removeValue(forKey: .baselineOffset)
  }
  editor.textStorage.addAttributes(attributes, range: range)
  editor.typingAttributes.merge(attributes) { _, new in new }
}
