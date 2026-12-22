import UIKit

// UILabel takes one paragraph height from the first run. Let TextKit break
// mixed text before choosing the advance and shared baseline of each line.
private final class NormalLayout: NSLayoutManager {
  var visibleEnd = Int.max
}

extension PlainTypographyLabel: NSLayoutManagerDelegate {
  func layoutManager(
    _ manager: NSLayoutManager, shouldSetLineFragmentRect line: UnsafeMutablePointer<CGRect>,
    lineFragmentUsedRect used: UnsafeMutablePointer<CGRect>,
    baselineOffset baseline: UnsafeMutablePointer<CGFloat>, in container: NSTextContainer,
    forGlyphRange glyphs: NSRange
  ) -> Bool {
    guard let text = manager.textStorage else { return false }
    guard firstParagraph(text)?.maximumLineHeight == 0 else { return false }
    let visibleEnd = (manager as? NormalLayout)?.visibleEnd ?? Int.max
    let end = min(NSMaxRange(glyphs), max(glyphs.location + 1, visibleEnd))
    let range = manager.characterRange(
      forGlyphRange: NSRange(glyphs.location..<end), actualGlyphRange: nil)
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
    guard leading || end < NSMaxRange(glyphs) && height > 0 else { return false }
    line.pointee.size.height = height
    used.pointee.size.height = height
    baseline.pointee = ascent
    return true
  }
}

func mixedLines(
  _ host: PlainTypographyLabel, _ label: UILabel, _ width: CGFloat, _ origin: CGPoint?
) -> (CGSize, CGFloat)? {
  guard let text = label.attributedText, let style = firstParagraph(text),
    style.maximumLineHeight == 0
  else { return nil }
  let all = NSRange(0..<text.length)
  var leading = false
  text.enumerateAttribute(.font, in: all) { value, _, stop in
    if let font = value as? UIFont, font.leading > 0 { (leading, stop.pointee) = (true, true) }
  }
  guard leading else { return nil }
  let storage = NSTextStorage(attributedString: text)
  // Paragraph truncation stops at the first line. Let the container truncate
  // only the last line after TextKit wraps the preceding lines.
  if label.numberOfLines > 1, style.lineBreakMode == .byTruncatingTail {
    let wrapping = style.mutableCopy() as! NSMutableParagraphStyle
    wrapping.lineBreakMode = .byWordWrapping
    storage.addAttribute(.paragraphStyle, value: wrapping, range: all)
  }
  let layout = NormalLayout()
  let container = NSTextContainer(size: paragraphBounds(width))
  container.lineFragmentPadding = 0
  container.maximumNumberOfLines = label.numberOfLines
  container.lineBreakMode = style.lineBreakMode
  layout.delegate = host
  layout.usesFontLeading = false
  layout.addTextContainer(container)
  storage.addLayoutManager(layout)
  var glyphs = layout.glyphRange(for: container)
  guard glyphs.length > 0 else { return nil }
  // TextKit reports the truncation range only after it lays out the line.
  var last: Int { NSMaxRange(glyphs) - 1 }
  let hidden = layout.truncatedGlyphRange(inLineFragmentForGlyphAt: last)
  if style.lineBreakMode == .byTruncatingTail, hidden.length > 0 {
    layout.visibleEnd = hidden.location
    layout.invalidateLayout(forCharacterRange: all, actualCharacterRange: nil)
    glyphs = layout.glyphRange(for: container)
  }
  if let origin {
    layout.drawBackground(forGlyphRange: glyphs, at: origin)
    layout.drawGlyphs(forGlyphRange: glyphs, at: origin)
  }
  var size = layout.usedRect(for: container).size
  if layout.visibleEnd != Int.max {
    // The container retains the taller first pass even after the last fragment shrinks.
    size.height = layout.lineFragmentUsedRect(forGlyphAt: last, effectiveRange: nil).maxY
  }
  return (size, layout.location(forGlyphAt: 0).y)
}
