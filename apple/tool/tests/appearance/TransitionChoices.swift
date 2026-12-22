import UIKit

extension SessionView {
  private func checkBackdrop(_ snapshot: Snapshot, _ check: (Bool, String) -> Void) {
    let id: UInt32 = 90
    let host = UIView(frame: CGRect(x: 10, y: 20, width: 160, height: 40))
    var glass = UIVisualEffectView(effect: nil)
    host.layer.speed = 0
    host.layer.timeOffset = 10
    host.addSubview(glass)
    addSubview(host)
    views[id] = host
    backdrops[id] = glass.layer
    defer {
      retireTransform(id)
      backdrops[id] = nil
      views[id] = nil
      snapshot.transform = nil
      host.removeFromSuperview()
    }
    var row = ExactSceneTransform()
    row.node = id
    row.transitions = 1 | 2 | 16
    row.layout_timing.duration = 1
    row.height_timing.duration = 1
    row.scale_timing.duration = 1
    row.opacity_timing.duration = 1
    let presenter = TransformHost.ensure(on: self)
    func resize(_ width: CGFloat, _ height: CGFloat, scale: Float = 1) {
      row.scale = scale
      host.bounds.size = CGSize(width: width, height: height)
      glass.frame = host.bounds
      host.layer.opacity = scale
      snapshot.transform = row
      presenter.sync(id, on: self)
      presenter.finish(in: self)
      CATransaction.flush()
    }
    func follows(_ width: CGFloat, _ height: CGFloat) -> Bool {
      guard let face = host.layer.presentation(), let effect = glass.layer.presentation() else {
        return false
      }
      return abs(face.bounds.width - width) < 1 && abs(face.bounds.height - height) < 1
        && abs(effect.bounds.width - width) < 1 && abs(effect.bounds.height - height) < 1
        && abs(effect.frame.minX - face.bounds.minX) < 1
        && abs(effect.frame.minY - face.bounds.minY) < 1
    }
    resize(160, 40)
    host.bounds.origin = CGPoint(x: 15, y: 42)
    resize(160, 40)
    check(follows(160, 40), "the backdrop moved after scrolling and an unrelated publication")
    resize(240, 80, scale: 0.8)
    host.layer.timeOffset += 0.5
    CATransaction.flush()
    check(follows(200, 60), "the material jumped to the final size")
    // A scrolling text view repositions the material between scene publications.
    host.bounds.origin = CGPoint(x: 26, y: 68)
    glass.frame = host.bounds
    CATransaction.flush()
    check(follows(200, 60), "scrolling displaced the material during layout")
    check(
      glass.layer.animation(forKey: "exact.opacity") == nil
        && glass.layer.animation(forKey: "exact.transform.scale.x") == nil,
      "a material repeated its parent's fade or scale")
    resize(160, 40)
    host.layer.timeOffset += 0.5
    CATransaction.flush()
    check(follows(180, 50), "the material jumped on reversal")
    backdrops[id] = nil
    resize(160, 40)
    check(glass.layer.animation(forKey: "exact.bounds.size.width") == nil, "retired material grew")
    backdrops[id] = glass.layer
    row.transitions = 8
    resize(160, 40)
    host.bounds.origin.y = 99
    resize(160, 60)
    host.layer.timeOffset += 0.5
    CATransaction.flush()
    check(follows(160, 50), "the material missed a height transition")
    row.height_timing.curve = .max
    resize(160, 60)
    check(follows(160, 60), "disabling height left an animated material")

    row.transitions = 16
    backdrops[id] = nil
    resize(160, 60)
    backdrops[id] = glass.layer
    resize(240, 80)
    host.layer.timeOffset += 0.25
    CATransaction.flush()
    check(follows(180, 65), "a newly attached material skipped the resize")
    let outgoing = glass
    outgoing.removeFromSuperview()
    glass = UIVisualEffectView(effect: nil)
    host.addSubview(glass)
    backdrops[id] = glass.layer
    resize(240, 80)
    check(follows(180, 65), "replacing a material lost the displayed size")
    host.layer.timeOffset += 0.25
    CATransaction.flush()
    check(follows(200, 70), "the replacement restarted the resize")
    check(outgoing.layer.animation(forKey: "exact.position.y") == nil, "old material kept moving")
    host.layer.timeOffset += 0.6
    CATransaction.flush()
    check(follows(240, 80), "the replacement missed the end of the resize")

    row.layout_timing.duration = 0
    row.layout_timing.delay = 1
    resize(160, 40)
    host.layer.timeOffset += 0.5
    CATransaction.flush()
    check(follows(240, 80), "the material moved during the delay")
    host.layer.timeOffset += 0.6
    CATransaction.flush()
    check(follows(160, 40), "the material missed the delayed step")
  }

  func checkVoice(_ snapshot: Snapshot, _ check: (Bool, String) -> Void) {
    checkBackdrop(snapshot, check)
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
