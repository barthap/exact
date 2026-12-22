import UIKit

// UILabel takes one paragraph height from the first run. Let TextKit break
// mixed text before choosing the advance and shared baseline of each line.
extension PlainTypographyLabel: NSLayoutManagerDelegate {
  func layoutManager(
    _ manager: NSLayoutManager, shouldSetLineFragmentRect line: UnsafeMutablePointer<CGRect>,
    lineFragmentUsedRect used: UnsafeMutablePointer<CGRect>,
    baselineOffset baseline: UnsafeMutablePointer<CGFloat>, in container: NSTextContainer,
    forGlyphRange glyphs: NSRange
  ) -> Bool {
    guard let text = manager.textStorage, text.length > 0,
      let style = text.attribute(.paragraphStyle, at: 0, effectiveRange: nil) as? NSParagraphStyle,
      style.maximumLineHeight == 0
    else { return false }
    let range = manager.characterRange(forGlyphRange: glyphs, actualGlyphRange: nil)
    var height: CGFloat = 0
    var ascent: CGFloat = 0
    var leading = false
    text.enumerateAttribute(.font, in: range) { value, _, _ in
      guard let font = value as? UIFont else { return }
      let pitch = normalLineHeight(font)
      leading = leading || pitch != nil
      height = max(height, pitch ?? font.lineHeight)
      ascent = max(ascent, typographyBaseline(font, pitch))
    }
    guard leading else { return false }
    line.pointee.size.height = height
    used.pointee.size.height = height
    baseline.pointee = ascent
    return true
  }
}

func mixedLines(
  _ host: PlainTypographyLabel, _ label: UILabel, _ width: CGFloat, _ origin: CGPoint?
) -> (CGSize, CGFloat)? {
  guard let text = label.attributedText, text.length > 0,
    let style = text.attribute(.paragraphStyle, at: 0, effectiveRange: nil) as? NSParagraphStyle,
    style.maximumLineHeight == 0
  else { return nil }
  var leading = false
  text.enumerateAttribute(.font, in: NSRange(location: 0, length: text.length)) { value, _, stop in
    if let font = value as? UIFont, font.leading > 0 { (leading, stop.pointee) = (true, true) }
  }
  guard leading else { return nil }
  let storage = NSTextStorage(attributedString: text)
  let layout = NSLayoutManager()
  let limit = width.isFinite ? width : .greatestFiniteMagnitude
  let container = NSTextContainer(size: CGSize(width: limit, height: .greatestFiniteMagnitude))
  container.lineFragmentPadding = 0
  container.maximumNumberOfLines = label.numberOfLines
  container.lineBreakMode = style.lineBreakMode
  layout.delegate = host
  layout.usesFontLeading = false
  layout.addTextContainer(container)
  storage.addLayoutManager(layout)
  let glyphs = layout.glyphRange(for: container)
  guard glyphs.length > 0 else { return nil }
  if let origin {
    layout.drawBackground(forGlyphRange: glyphs, at: origin)
    layout.drawGlyphs(forGlyphRange: glyphs, at: origin)
  }
  return (layout.usedRect(for: container).size, layout.location(forGlyphAt: 0).y)
}
