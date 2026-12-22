import UIKit

class GrowingTextArea: SceneTextArea {
  #if TYPOGRAPHY
    private static let unstyled = (
      font: UIFont?.none, height: CGFloat?.none, normal: false, alignment: NSTextAlignment.natural
    )
    private var line = unstyled

    override func textInputApplyStyle(
      font: UIFont, adjustsFont: Bool, color: UIColor, alignment: NSTextAlignment?
    ) {
      super.textInputApplyStyle(
        font: font, adjustsFont: adjustsFont, color: color, alignment: alignment)
      guard markedTextRange == nil else { return }
      let row = growsWithContent ? textInputHost?.textStyle(UInt32(clamping: tag)) : nil
      let normal = row?.line_height_set == 0
      let height = normal ? normalLineHeight(font) : row.map { CGFloat($0.line_height) }
      let next = height == nil ? Self.unstyled : (font, height, normal, textAlignment)
      if line != next {
        line = next
        applyEditorLineMetrics(self, font, height, normal: line.normal)
        let value = placeholderLabel.text ?? ""
        if height == nil { placeholderLabel.attributedText = nil }
        textInputSetPlaceholder(value, colour: placeholderLabel.textColor)
      }
    }

    override var text: String! {
      didSet {
        if let height = line.height, let font, markedTextRange == nil {
          applyEditorLineMetrics(self, font, height, normal: line.normal)
        }
      }
    }

    override func textInputSetPlaceholder(_ value: String, colour: UIColor?) {
      super.textInputSetPlaceholder(value, colour: colour)
      guard let font = line.font, let height = line.height else { return }
      placeholderLabel.attributedText = NSAttributedString(
        string: value, attributes: lineAttributes(font, height, line.alignment))
    }
  #endif

  private var growsWithContent: Bool {
    let hints: ExactSceneFieldHints? = textInputHost?.snapshot?.row(
      UInt32(clamping: tag), .fieldhints)
    return hints?.content_sizing == 1
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    // A non-scrolling UITextView can retain its old contentSize after an assignment.
    let limit = CGSize(width: bounds.width, height: .greatestFiniteMagnitude)
    let pixel = 1 / max(1, traitCollection.displayScale)
    let scroll = !growsWithContent || sizeThatFits(limit).height - bounds.height > pixel
    if isScrollEnabled != scroll { isScrollEnabled = scroll }
    if !scroll && contentOffset != .zero { contentOffset = .zero }
  }
}
