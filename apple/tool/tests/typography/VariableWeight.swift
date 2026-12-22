import CoreText
import UIKit

enum SceneKernelFontVariantNumeric: UInt32 { case tabularnums = 1 }
enum SceneTable { case heading }
struct ExactSceneHeading { let weight: UInt32 }
struct ExactSceneTextStyle {
  let family: UInt32 = 8
  let weight: UInt32
  let own_weight: UInt32
  let slant: UInt32 = 0
  let numeric: UInt32 = 0
}
struct Snapshot {
  let heading: ExactSceneHeading
  let authored: Bool
  func row<T>(_ id: UInt32, _ table: SceneTable) -> T? {
    id == 2 ? heading as? T : nil
  }
}
@MainActor final class SessionView: NSObject {
  var snapshot: Snapshot?
  func textStyle(_ id: UInt32) -> ExactSceneTextStyle? {
    snapshot.map {
      ExactSceneTextStyle(
        weight: id == 1 && $0.authored ? $0.heading.weight : 0, own_weight: $0.authored ? 1 : 0)
    }
  }
}

@main
struct VariableWeight {
  static func main() throws {
    let view = SessionView()
    let host = view.customFontsHost
    let url = Bundle.main.url(forResource: "InterVariable", withExtension: "ttf")!
    let data = try Data(contentsOf: url)
    let desc = CTFontManagerCreateFontDescriptorFromData(data as CFData)!
    let regular = CTFontCreateWithFontDescriptor(desc, 17, nil)
    let family = CTFontCopyFamilyName(regular) as String
    let tag = NSNumber(value: UInt32(0x7767_6874))

    func width(_ font: CTFont) -> Double {
      let text = NSAttributedString(string: "Weight", attributes: [.font: font])
      return CTLineGetTypographicBounds(CTLineCreateWithAttributedString(text), nil, nil, nil)
    }

    for stack: UInt32 in [8, 9, 10] {
      for weight: UInt32 in [0, 100, 350, 400, 525, 600, 650, 900] {
        let requested = weight == 0 ? 400 : weight
        let expected = stack == 10 ? 525 : min(650, max(350, requested))
        let label = host.resolveUIFont(family: stack, size: 17, weight: weight, slant: 0)!
        let worker = host.resolveCTFont(family: stack, size: 17, weight: weight, slant: 0)!
        for font in [label as CTFont, worker] {
          precondition(CTFontCopyFamilyName(font) as String == family)
          let axes = CTFontCopyVariation(font) as? [NSNumber: NSNumber]
          precondition(
            (axes?[tag]?.uint32Value ?? 400) == expected, "stack \(stack), weight \(weight)")
          if expected == 400 {
            precondition(abs(width(font) - width(regular)) < 1.0 / 64)
          }
        }
        precondition(abs(width(label) - width(worker)) < 1.0 / 64)
      }
    }
    let weights: [(UInt32, UIFont.Weight)] = [(500, .medium), (600, .semibold), (400, .regular)]
    for (weight, trait) in weights {
      view.snapshot = Snapshot(heading: ExactSceneHeading(weight: weight), authored: true)
      let fallback = UIFont.systemFont(ofSize: 17, weight: trait)
      let body = view.resolveSessionFontFamily(1, fallback: fallback)
      let heading = view.resolveSessionFontFamily(2, fallback: fallback)
      let worker = host.resolveCTFont(family: 8, size: 17, weight: weight, slant: 0)!
      precondition(heading == body, "heading and text differ at weight \(weight)")
      precondition(abs(width(heading) - width(worker)) < 1.0 / 64)
    }
    // A default heading and unweighted text should both follow the platform font's bold trait.
    view.snapshot = Snapshot(heading: ExactSceneHeading(weight: 600), authored: false)
    let fallback = UIFont.systemFont(ofSize: 17, weight: .semibold)
    let implicit = view.resolveSessionFontFamily(2, fallback: fallback)
    let expected = view.resolveSessionFontFamily(1, fallback: fallback)
    precondition(implicit == expected, "unweighted heading lost its default face")
    let bold = host.resolveUIFont(family: 11, size: 17, weight: 700, slant: 0)!
    precondition(
      bold.familyName == "Georgia" && bold.fontDescriptor.symbolicTraits.contains(.traitBold))
    print("Variable weights passed")
  }
}
