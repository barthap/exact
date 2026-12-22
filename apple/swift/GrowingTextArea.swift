import UIKit

class GrowingTextArea: SceneTextArea {
  override func layoutSubviews() {
    super.layoutSubviews()
    let hints: ExactSceneFieldHints? = textInputHost?.snapshot?.row(
      UInt32(clamping: tag), .fieldhints)
    // A non-scrolling UITextView can retain its old contentSize after an assignment.
    let limit = CGSize(width: bounds.width, height: .greatestFiniteMagnitude)
    let pixel = 1 / max(1, traitCollection.displayScale)
    let scroll = hints?.content_sizing != 1 || sizeThatFits(limit).height - bounds.height > pixel
    if isScrollEnabled != scroll { isScrollEnabled = scroll }
    if !scroll && contentOffset != .zero { contentOffset = .zero }
  }
}
