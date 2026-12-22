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
    guard let text = manager.textStorage, text.length > 0,
      let style = text.attribute(.paragraphStyle, at: 0, effectiveRange: nil) as? NSParagraphStyle,
      style.maximumLineHeight == 0
    else { return false }
    let visibleEnd = (manager as? NormalLayout)?.visibleEnd ?? Int.max
    let end = min(NSMaxRange(glyphs), max(glyphs.location + 1, visibleEnd))
    let visible = NSRange(glyphs.location..<end)
    let range = manager.characterRange(forGlyphRange: visible, actualGlyphRange: nil)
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
  // Paragraph truncation stops at the first line. Let the container truncate
  // only the last line after TextKit wraps the preceding lines.
  if label.numberOfLines > 1, style.lineBreakMode == .byTruncatingTail {
    let wrapping = style.mutableCopy() as! NSMutableParagraphStyle
    wrapping.lineBreakMode = .byWordWrapping
    storage.addAttribute(.paragraphStyle, value: wrapping, range: NSRange(0..<storage.length))
  }
  let layout = NormalLayout()
  let limit = width.isFinite ? width : .greatestFiniteMagnitude
  let container = NSTextContainer(size: CGSize(width: limit, height: .greatestFiniteMagnitude))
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
  if style.lineBreakMode == .byTruncatingTail {
    let hidden = layout.truncatedGlyphRange(inLineFragmentForGlyphAt: NSMaxRange(glyphs) - 1)
    if hidden.length > 0 {
      layout.visibleEnd = hidden.location
      layout.invalidateLayout(
        forCharacterRange: NSRange(location: 0, length: text.length), actualCharacterRange: nil)
      glyphs = layout.glyphRange(for: container)
    }
  }
  if let origin {
    layout.drawBackground(forGlyphRange: glyphs, at: origin)
    layout.drawGlyphs(forGlyphRange: glyphs, at: origin)
  }
  var size = layout.usedRect(for: container).size
  if layout.visibleEnd != Int.max {
    // The container retains the taller first pass even after the last fragment shrinks.
    size.height =
      layout.lineFragmentUsedRect(forGlyphAt: NSMaxRange(glyphs) - 1, effectiveRange: nil).maxY
  }
  return (size, layout.location(forGlyphAt: 0).y)
}
