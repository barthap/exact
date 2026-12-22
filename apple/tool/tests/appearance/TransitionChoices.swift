import UIKit

extension SessionView {
  func checkVoice(_ snapshot: Snapshot, _ check: (Bool, String) -> Void) {
    let id: UInt32 = 89
    let button = UIButton(frame: CGRect(x: 20, y: 120, width: 100, height: 44))
    button.setTitle("Voice", for: .normal)
    button.backgroundColor = .systemBlue
    let layer = button.layer
    layer.speed = 0
    layer.timeOffset = 10
    views[id] = button
    defer {
      retireTransform(id)
      views.removeValue(forKey: id)
      snapshot.transform = nil
      button.removeFromSuperview()
    }
    let presenter = TransformHost.ensure(on: self)
    var row = ExactSceneTransform()
    row.node = id
    row.transitions = 2
    row.scale = 1
    func update(
      _ target: Float, _ seconds: Float, _ curve: UInt32, hold: Double = 0, commit: Bool = true
    ) {
      row.opacity_timing.duration = seconds
      row.opacity_timing.curve = curve
      snapshot.transform = row
      layer.opacity = target
      presenter.sync(id, on: self)
      presenter.finish(in: self)
      layer.timeOffset += hold
      if commit { CATransaction.flush() }
    }
    func sample(_ elapsed: Double, _ expected: Float, _ label: String) {
      layer.timeOffset += elapsed
      CATransaction.flush()
      let shown = layer.presentation()?.opacity ?? -1
      check(abs(shown - expected) < 0.015, "\(label) expected \(expected), displayed \(shown)")
    }
    // Both targets arrive before the first frame has a presentation layer.
    update(1, 0.5, 3, commit: false)
    update(0.5, 0.11, 0, commit: false)
    update(1, 0.5, 3, commit: false)
    check(layer.animation(forKey: "exact.opacity") == nil, "an unseen fade left a reversal")
    addSubview(button)
    sample(0, 1, "first visible frame")
    // Preparing the keyboard can hold the transaction longer than the fade.
    update(0.5, 0.11, 0, hold: 0.12)
    sample(0, 1, "press at commit")
    sample(0.055, 0.75, "press")
    update(0.5, 0.5, 3)
    sample(0.0275, 0.625, "changed timing")
    update(0.5, 0, 0)
    sample(0, 0.625, "zero duration without a new target")
    sample(0.0275, 0.5, "pressed")
    update(1, 0.5, 3)
    sample(0.25, 0.8423, "release")
    sample(0.25, 1, "released")
    update(0.5, 0.11, 0)
    sample(0.055, 0.75, "before reversal")
    update(1, 0.5, 3)
    sample(0, 0.75, "reversal start")
    sample(0.125, 0.9212, "shortened release")
    update(1, 0, .max)
    sample(0, 1, "Reduce Motion cancels")
    update(0.5, 0, .max)
    sample(0, 0.5, "Reduce Motion tracks the target")
    update(1, 0.5, 3)
    sample(0.25, 0.8423, "release after Reduce Motion")
    sample(0.25, 1, "release complete")
    update(0.5, 0.11, 0)
    sample(0.055, 0.75, "half press")
    update(1, 0.5, 3, commit: false)
    update(0.5, 0.11, 0)
    sample(0.0275, 0.625, "reversal before commit")
    update(1, 0, .max)
    update(0.5, 0.11, 0)
    sample(0.055, 0.75, "half press after reset")
    update(1, 0.5, 3)
    sample(0.125, 0.9212, "first reversal")
    update(0.5, 0.11, 0)
    // The first reversal travelled 68.46% of half the distance.
    sample(0.04633, 0.7106, "second reversal")
    sample(0.04633, 0.5, "second reversal complete")
    row.opacity_timing.delay = 0.1
    update(1, 0.5, 3)
    sample(0.05, 0.5, "release delay")
    update(0.5, 0.11, 0)
    check(
      layer.animation(forKey: "exact.opacity") == nil, "a reversal during the delay kept a clock")
    let paint = CALayer()
    paint.speed = 0
    paint.timeOffset = 10
    let background = BackgroundTransition()
    background.configure(row.opacity_timing)
    func fill(_ color: UIColor) {
      paint.backgroundColor = color.cgColor
      background.painted(paint, reduced: false)
    }
    fill(.black)
    fill(.white)
    check(paint.animation(forKey: BackgroundTransition.key) != nil, "missing delayed color")
    fill(.black)
    check(
      paint.animation(forKey: BackgroundTransition.key) == nil, "an unseen color kept a clock")
    update(1, 0, 0)
    sample(0.05, 0.5, "delayed step")
    sample(0.06, 1, "delayed step complete")
  }
}
