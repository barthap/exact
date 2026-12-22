import CoreText
import UIKit

// NSString.size includes optical tracking for tabular figures. Exclude
// spaces because SF Pro Display kerns ". " and ", " at 20 pt and above.
private final class AsciiGlyphTable {
  let height: CGFloat
  private var widths = [CGFloat](repeating: .nan, count: 128)

  init(_ font: UIFont) {
    let attrs: [NSAttributedString.Key: Any] = [.font: font]
    height = ("0" as NSString).size(withAttributes: attrs).height
    var chars = Array("0123456789.,+-:%$".utf16)
    var glyphs = [CGGlyph](repeating: 0, count: chars.count)
    CTFontGetGlyphsForCharacters(font as CTFont, &chars, &glyphs, chars.count)
    for i in chars.indices where glyphs[i] != 0 {
      let size = (String(UnicodeScalar(chars[i])!) as NSString).size(withAttributes: attrs)
      if size.height == height { widths[Int(chars[i])] = size.width }
    }
  }

  func size(_ text: Slice<UnsafeBufferPointer<UInt8>>) -> CGSize? {
    var sum: CGFloat = 0
    for byte in text {
      guard byte < 128, !widths[Int(byte)].isNaN else { return nil }
      sum += widths[Int(byte)]
    }
    return CGSize(width: sum, height: height)
  }
}

final class TextMeasurementResources {
  var breaks: CFStringTokenizer?
  private struct Style: Hashable {
    let font: MeasurementFont, height: CGFloat?, alignment: UInt32, mode: NSLineBreakMode
    let spacing: Float, direction: UInt32, useBounds: Bool, hyphenate: Bool
  }
  private var attributes: [Style: [NSAttributedString.Key: Any]] = [:]
  private var ascii: [UIFont: AsciiGlyphTable] = [:]
  private lazy var label = TypographyLabel()
  private lazy var projection = makeSizingLabel()
  func measure(
    _ runs: UnsafeBufferPointer<ExactSceneMeasureRun>, _ p: ExactSceneMeasureParagraph,
    _ bytes: UnsafeBufferPointer<UInt8>, _ width: Float,
    _ resolveFont: (ExactSceneResolvedStyle) -> UIFont
  ) -> ExactSceneMetrics {
    var baseline: CGFloat = 0
    var height: CGFloat? = p.strut.line_height_set == 0 ? nil : CGFloat(p.strut.line_height)
    #if DEVELOPMENT
      if ProcessInfo.processInfo.arguments.contains("line-height-drawn-not-measured") {
        height = nil
      }
    #endif
    let single = runs.count == 1 ? resolveFont(runs[0].style) : nil
    if height == nil, let single { height = normalLineHeight(single) }
    // Keep authored line boxes fractional through layout. Rounding each paragraph
    // before stacking it would move every following baseline.
    func fittedHeight(_ value: CGFloat) -> Float {
      if height != nil { return Float(value) }
      let scale = max(1, UITraitCollection.current.displayScale)
      return Float(ceil(value * scale) / scale)
    }
    func metrics(_ width: Float, _ height: Float, _ baseline: CGFloat) -> ExactSceneMetrics {
      let first = clampBaseline(baseline, height: height)
      return ExactSceneMetrics(width: width, height: height, baseline: first)
    }
    let settings = paragraphSettings(p.clamp, p.overflow, p.whitespace)
    let rtl = p.direction == SceneKernelDirection.rtl.rawValue
    let minimum = width == 0 && width.sign == .minus
    let simple = single != nil && runs[0].style.spacing == 0 && !rtl
    if simple, let font = single, let run = runs.first, run.text_count > 0,
      Int(run.text_offset) + Int(run.text_count) <= bytes.count
    {
      var size: CGSize?
      if run.style.numeric == SceneKernelFontVariantNumeric.tabularnums.rawValue,
        MeasurementFont(run.style, bytes).usesPlainSystemFont
      {
        if ascii[font] == nil {
          if ascii.count == 64 { ascii.removeAll(keepingCapacity: true) }
          ascii[font] = AsciiGlyphTable(font)
        }
        size = ascii[font]?.size(
          bytes[Int(run.text_offset)..<Int(run.text_offset + run.text_count)])
      }
      if size == nil {
        let text = measurementText(run, bytes)
        let spaceExceedsOffer = minimum && run.style.family <= 2
        if !text.utf8.contains(where: { $0 == 9 || $0 == 10 || ($0 == 32 && spaceExceedsOffer) })
          && isCleanParagraph(text, SceneKernelWhiteSpace(rawValue: p.whitespace)!)
        {
          size = (text as NSString).size(withAttributes: [.font: font])
        }
      }
      if let s = size, height.map({ (s.height / $0).rounded() <= 1 }) ?? true,
        !width.isFinite || layoutAdvance(s.width) <= width
      {
        let h = fittedHeight(height ?? s.height)
        return metrics(layoutAdvance(s.width), h, typographyBaseline(font, height))
      }
    }
    let hyphenate = p.hyphens == SceneKernelHyphens.auto.rawValue
    // Let the same label choose discretionary breaks in measurement and display.
    let useBounds = simple && !hyphenate && settings.0 == 0 && settings.1 == .byWordWrapping
    func buildRun(_ run: ExactSceneMeasureRun) -> NSAttributedString {
      let font = single ?? resolveFont(run.style)
      baseline = max(baseline, typographyBaseline(font, height))
      let style = Style(
        font: MeasurementFont(run.style, bytes), height: height, alignment: p.alignment,
        mode: settings.1, spacing: run.style.spacing, direction: p.direction, useBounds: useBounds,
        hyphenate: hyphenate)
      let text = measurementText(run, bytes)
      if let hit = attributes[style] { return NSAttributedString(string: text, attributes: hit) }
      var built = lineAttributes(
        font, height, textAlignment(p.alignment), settings.1, CGFloat(run.style.spacing),
        rtl ? .rightToLeft : .leftToRight, hyphenate: hyphenate)
      // boundingRect shortens line fragments for a positive offset. The
      // baseline is measured separately. Keep UILabel's attributes intact.
      if useBounds, height != nil { built[.baselineOffset] = 0 }
      if attributes.count == 64 { attributes.removeAll(keepingCapacity: true) }
      attributes[style] = built
      return NSAttributedString(string: text, attributes: built)
    }
    let content: NSAttributedString =
      runs.count == 1
      ? buildRun(runs[0])
      : runs.reduce(into: NSMutableAttributedString()) { $0.append(buildRun($1)) }
    let paragraph = paragraphText(content, p.whitespace)
    let prewrap = p.whitespace == SceneKernelWhiteSpace.prewrap.rawValue
    let final = prewrap ? prewrappedLayout(paragraph) : paragraph
    let box = paragraphBounds(CGFloat(fittingWidth(width, final, p.wrap, self)))
    if useBounds {
      let rect = final.boundingRect(
        with: box, options: [.usesLineFragmentOrigin, .usesFontLeading], context: nil)
      // TextKit keeps the inline advance of preserved editor lines between physical pixels.
      let advance = minimum || prewrap ? layoutAdvance(rect.width) : Float(ceil(rect.width))
      return metrics(advance, fittedHeight(fullLines(rect.size, height).height), baseline)
    }
    label.numberOfLines = settings.0
    label.lineBreakMode = settings.1
    label.attributedText = final
    defer { label.attributedText = nil }
    let mixed = single == nil && height == nil ? mixedLines(label, label, box.width, nil) : nil
    let size = mixed?.0 ?? label.sizeThatFits(box, projection: projection)
    if mixed == nil { projection.attributedText = nil }
    let h = mixed == nil ? Float(size.height) : fittedHeight(size.height)
    return metrics(Float(ceil(size.width)), h, mixed?.1 ?? baseline)
  }
}
