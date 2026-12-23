import UIKit

extension SessionView {
  @objc func press(_ control: UIControl, forEvent event: UIEvent? = nil) {
    let touch = event?.touches(for: control)?.first { $0.phase == .ended }
    controlPress(control, detail: touch.map { UInt32(clamping: max(1, $0.tapCount)) } ?? 0)
  }

  #if CAPTURED_SHOWN || CANVAS_FIELD_EVENTS
    func pointerPress(_ input: ShownTarget, detail: UInt32) -> Bool {
      guard detail > 0 else { return false }
      if postNativeInput(input, .activate, value: "0,0,0,\(detail)") {
        runPosted(shown: true, activation: true)
      }
      return true
    }
  #else
    func pointerPress(_ target: ExactSceneTarget, detail: UInt32) -> Bool {
      guard detail > 0 else { return false }
      if postNativeInput(NativeTarget(target: target), .activate, value: "0,0,0,\(detail)") {
        runPosted(activation: true)
      }
      return true
    }
  #endif
}
