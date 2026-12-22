use super::{anim_op, wire};

pub(super) fn checks() -> String {
    let mut hold = anim_op("hold", 0., 0., 1., 0, 1, false, 1., 0.55);
    hold.stops[1].scale = Some(2.);
    let hold_wire = wire(&[hold], &[]);
    let mut angle = anim_op("angle", 0., 0., 1., 0, 1, false, 1., 1.);
    for stop in &mut angle.stops {
        stop.opacity = None;
        stop.rotate = Some(stop.offset * 90.);
    }
    let angle_wire = wire(&[angle], &[]);
    format!(
        r#"
  let gesture = GestureProbe(session, btnId)
  let motion = MotionHost.attached(to: session)!
  motion.reduceMotionOverride = false
  func checkPressCurve(_ expected: Bool) {{
    let key = "exact.press.transform"
    let curve = control.layer.animation(forKey: key) as? CABasicAnimation
    check((curve != nil) == expected, "unexpected press curve on the control")
    for layer in [paintLayer, gesture.hostSession.shadow] {{
      let other = layer.animation(forKey: key) as? CABasicAnimation
      check(curve?.duration == other?.duration &&
        (curve?.fromValue as? NSValue) == (other?.fromValue as? NSValue) &&
        (curve?.toValue as? NSValue) == (other?.toValue as? NSValue),
        "paint or shadow departed from the press curve")
    }}
  }}

  // The first shadow and border can appear separately during release.
  session.layers.removeValue(forKey: btnId)
  triggerEvent(control, .touchDown)
  triggerEvent(control, .touchUpOutside)
  CATransaction.flush()
  func checkRelease(_ layer: CALayer, _ key: String) {{
    let live = control.layer.animation(forKey: key) as? CABasicAnimation
    let joined = layer.animation(forKey: key) as? CABasicAnimation
    check(live != nil && joined?.beginTime == live?.beginTime &&
      joined?.duration == live?.duration &&
      (joined?.fromValue as? NSValue) == (live?.fromValue as? NSValue) &&
      (joined?.toValue as? NSValue) == (live?.toValue as? NSValue),
      "the new sibling missed the release curve for \(key)")
  }}
  let newShadow = gesture.hostSession.shadow
  // The outer shadow shares the control's layer clock in BoxShadowHost.
  suppressLayerActions(newShadow)
  newShadow.bounds = control.bounds
  session.layer.insertSublayer(newShadow, below: paintLayer)
  session.pressShadows[btnId] = newShadow
  session.syncMotionApply([btnId])
  checkRelease(newShadow, "exact.press.transform")
  check(newShadow.animation(forKey: "exact.press.opacity") == nil,
    "the shadow inherited the button's opacity")
  let border = CALayer()
  session.layer.addSublayer(border)
  session.layers[btnId] = border
  border.transform = control.layer.transform
  border.opacity = control.layer.opacity
  session.syncMotionApply([btnId])
  checkRelease(border, "exact.press.transform")
  checkRelease(border, "exact.press.opacity")
  border.removeFromSuperlayer()
  session.layers[btnId] = paintLayer

  // A quick tap in a scroll view can arrive in a single transaction.
  let pressScaleKey = "exact.press.transform"
  let pressFillKey = "exact.press.backgroundColor"
  let pressOpacityKey = "exact.press.opacity"
  let oldFill = paintLayer.backgroundColor
  let activations = session.activateCount
  for event: UIControl.Event in [.touchCancel, .touchDragExit, .touchUpOutside] {{
    triggerEvent(control, .touchDown)
    triggerEvent(control, event)
    check(control.layer.animation(forKey: pressScaleKey)?.fillMode != .backwards,
      "cancelled press landed as a tap")
    check(paintLayer.animation(forKey: pressFillKey)?.speed == 1,
      "a cancelled press waited for activation")
  }}
  CATransaction.flush()
  triggerEvent(control, .touchDown)
  let pressedFill = paintLayer.backgroundColor
  let tapUp = CACurrentMediaTime()
  triggerEvent(control, .touchUpInside)
  check(session.activateCount == activations + 1 && abs(control.layer.transform.m12 - 2) < 0.001,
    "tap should dispatch once and restore the model immediately")
  let tap = control.layer.animation(forKey: pressScaleKey) as! CABasicAnimation
  check(tap.fillMode == .backwards &&
    tap.beginTime >= control.layer.convertTime(tapUp, from: nil) + 1.0 / 60 - 0.0001 &&
    abs(tap.duration - 0.12) < 0.0001, "quick tap lost its pressed frame")
  check(abs((tap.fromValue as! NSValue).caTransform3DValue.m12 - 1.9) < 0.001 &&
    abs((tap.toValue as! NSValue).caTransform3DValue.m12 - 2) < 0.001,
    "release must start pressed on the rotated control")
  var point = [Float](repeating: 0, count: 2)
  for (i, x) in [(1, Float(0.16)), (2, Float(0.3))] {{
    tap.timingFunction?.getControlPoint(at: i, values: &point)
    check(abs(point[0] - x) < 0.0001 && point[1] == 1, "wrong press easing")
  }}
  checkRelease(newShadow, pressScaleKey)
  checkRelease(paintLayer, pressScaleKey)
  checkRelease(paintLayer, pressOpacityKey)
  let fade = control.layer.animation(forKey: pressOpacityKey) as! CABasicAnimation
  let fill = paintLayer.animation(forKey: pressFillKey) as! CABasicAnimation
  check(fade.beginTime == tap.beginTime && fill.beginTime == tap.beginTime &&
    abs((fade.fromValue as! NSNumber).floatValue - 0.4) < 0.001 &&
    (fill.fromValue as! CGColor) == pressedFill, "quick tap split its paint channels")
  check(fill.speed == 0 && fill.timeOffset == 0 && tap.speed == 1 && fade.speed == 1,
    "the tap fill faded before selection could publish")
  // The push gates the retained outgoing control before the first display commit.
  let pageId: UInt32 = 720
  snap.nodes[pageId] = ExactSceneNode(node: pageId, generation: 1, width: 390, height: 844)
  let oldParent = snap.parents.updateValue(Int64(pageId), forKey: btnId)
  // Ordinary route content has no native chrome cover row.
  snap.coveredEntries.insert(pageId)
  control.isEnabled = false
  control.isUserInteractionEnabled = false
  session.syncMotionApply([btnId])
  check(control.layer.animation(forKey: pressScaleKey)?.beginTime == tap.beginTime &&
    paintLayer.animation(forKey: pressFillKey)?.beginTime == fill.beginTime &&
    control.layer.animation(forKey: pressOpacityKey)?.beginTime == fade.beginTime,
    "covering a released tap erased its pressed frame")
  checkPressCurve(true)
  snap.nodes[btnId]?.flags = SceneFlag.disabled
  session.syncMotionApply([btnId])
  checkPressCurve(false)
  check(paintLayer.animation(forKey: pressFillKey) == nil, "disabled outgoing control kept a release")
  snap.nodes[btnId]?.flags = 0
  snap.coveredEntries.remove(pageId)
  // Native chrome supplies a separate cover row. Authored inertness above it still wins.
  control.isEnabled = true
  control.isUserInteractionEnabled = true
  session.syncMotionApply([btnId])
  triggerEvent(control, .touchDown)
  triggerEvent(control, .touchUpInside)
  snap.covered[btnId] = ExactSceneCovered(whole: 1)
  control.isEnabled = false
  control.isUserInteractionEnabled = false
  session.syncMotionApply([btnId])
  checkPressCurve(true)
  snap.nodes[pageId]?.flags = SceneFlag.authoredInert
  session.syncMotionApply([btnId])
  checkPressCurve(false)
  check(paintLayer.animation(forKey: pressFillKey) == nil, "inert ancestor kept a covered release")
  snap.covered[btnId] = nil
  snap.parents[btnId] = oldParent
  snap.nodes[pageId] = nil
  control.isEnabled = true
  control.isUserInteractionEnabled = true
  session.syncMotionApply([btnId])
  triggerEvent(control, .touchDown)
  triggerEvent(control, .touchUpInside)
  paintLayer.backgroundColor = pressedFill
  session.syncMotionApply([btnId])
  check(paintLayer.animation(forKey: pressFillKey) == nil, "release hid the new selection")
  checkPressCurve(true)
  func drainTap() {{
    var drained = false
    afterFrameCommit {{ DispatchQueue.main.async {{ drained = true }} }}
    let deadline = Date().addingTimeInterval(2)
    while !drained && Date() < deadline {{
      RunLoop.main.run(mode: .default, before: deadline)
    }}
    check(drained, "the tap did not finish")
  }}
  drainTap()
  check(paintLayer.animation(forKey: pressFillKey) == nil,
    "a queued release hid the new selection")
  paintLayer.backgroundColor = oldFill
  // A moving bar can defer acknowledgement for more than one commit.
  paintLayer.speed = 0
  for deferrals in [0, 1, 2] {{
    var allowAck = false
    var waits = 0
    var followUp = false
    let ack = CFRunLoopObserverCreateWithHandler(
      nil, CFRunLoopActivity.beforeWaiting.rawValue, true, 1_500_000
    ) {{ observer, _ in
      if !allowAck {{
        waits += 1
        return
      }}
      CFRunLoopObserverInvalidate(observer)
      session.acknowledgement = nil
      DispatchQueue.main.async {{
        check(paintLayer.animation(forKey: pressFillKey)?.speed == 0,
          "the release ran before the pending frame delivered its selection")
        paintLayer.backgroundColor = pressedFill
        session.syncMotionApply([btnId])
        followUp = true
      }}
    }}
    // A layout can publish another frame between the tap and its queued input turn.
    if deferrals == 1 {{
      afterFrameCommit {{ DispatchQueue.main.async {{ session.acknowledgement = ack }} }}
    }} else {{
      session.acknowledgement = ack
    }}
    paintLayer.backgroundColor = oldFill
    triggerEvent(control, .touchDown)
    triggerEvent(control, .touchUpInside)
    CFRunLoopAddObserver(CFRunLoopGetMain(), ack, .commonModes)
    for _ in 0..<deferrals {{
      drainTap()
      check(!followUp && paintLayer.animation(forKey: pressFillKey)?.speed == 0,
        "the fill resumed while a bar still deferred acknowledgement")
    }}
    check(waits >= deferrals, "the bar did not hold the pending frame")
    if deferrals == 2 {{
      // Leave the main queue idle for one display interval while the bar holds the frame.
      let before = waits
      RunLoop.main.run(until: Date(timeIntervalSinceNow: 1.0 / 60))
      check(waits - before < 100, "a paused fill kept waking the main queue")
    }}
    allowAck = true
    drainTap()
    check(followUp && paintLayer.animation(forKey: pressFillKey) == nil,
      "a late release hid the selection after presentation")
  }}
  func nextPublication() -> CFRunLoopObserver {{
    CFRunLoopObserverCreateWithHandler(
      nil, CFRunLoopActivity.beforeWaiting.rawValue, false, 1_500_000
    ) {{ _, _ in }}
  }}
  // A sheet can keep the tap's own frame open long after its contents have applied.
  let sheet = nextPublication()
  session.onPress = {{
    let completion = motion.pressCompletion(btnId)
    DispatchQueue.main.async {{
      session.acknowledgement = sheet
      completion?(true)
    }}
  }}
  paintLayer.backgroundColor = oldFill
  triggerEvent(control, .touchDown)
  triggerEvent(control, .touchUpInside)
  session.onPress = nil
  drainTap()
  check(session.acknowledgement === sheet && paintLayer.animation(forKey: pressFillKey)?.speed == 1,
    "a sheet held its own button pressed")

  // A different tap waits behind a layout, even if the first tap finishes late.
  let earlierPress = motion.pressCompletion(btnId)
  paintLayer.backgroundColor = oldFill
  session.acknowledgement = nextPublication()
  triggerEvent(control, .touchDown)
  triggerEvent(control, .touchUpInside)
  session.acknowledgement = nextPublication()
  motion.pressCompletion(btnId)?(false)
  earlierPress?(true)
  drainTap()
  check(paintLayer.animation(forKey: pressFillKey)?.speed == 0,
    "the release outran the layout ahead of the tap")
  session.acknowledgement = nextPublication()
  drainTap()
  check(paintLayer.animation(forKey: pressFillKey)?.speed == 1,
    "an unrelated publication kept the button pressed")

  // The input runs behind a layout. Its own publication then opens a sheet.
  paintLayer.backgroundColor = oldFill
  session.acknowledgement = nextPublication()
  triggerEvent(control, .touchDown)
  triggerEvent(control, .touchUpInside)
  motion.pressCompletion(btnId)?(false)
  drainTap()
  check(paintLayer.animation(forKey: pressFillKey)?.speed == 0,
    "the fill resumed before the layout ahead of the input finished")
  session.acknowledgement = nextPublication()
  drainTap()
  check(paintLayer.animation(forKey: pressFillKey)?.speed == 1,
    "the fill waited for the sheet after waiting for its preceding layout")
  session.acknowledgement = nil

  paintLayer.backgroundColor = oldFill
  triggerEvent(control, .touchDown)
  triggerEvent(control, .touchUpInside)
  drainTap()
  let resumed = paintLayer.animation(forKey: pressFillKey) as? CABasicAnimation
  check(resumed?.speed == 1 && (resumed?.toValue as! CGColor) == oldFill,
    "a tap without a selection change kept the pressed fill")
  paintLayer.backgroundColor = pressedFill
  session.refreshMotionAppearance()
  check(paintLayer.animation(forKey: pressFillKey) == nil,
    "a released fill hid an appearance change")

  // The ancestor is the only changed scene row. UIKit resolves the descendant's fill.
  let scope = UIView(frame: session.bounds)
  session.addSubview(scope)
  scope.addSubview(control)
  scope.overrideUserInterfaceStyle = .light
  paintLayer.traitOwner = control
  session.style(btnId)
  triggerEvent(control, .touchDown)
  triggerEvent(control, .touchUpInside)
  drainTap()
  check(paintLayer.animation(forKey: pressFillKey)?.speed == 1,
    "the light scope did not start its release")
  let swatchId: UInt32 = 823
  let swatch = UIView(frame: control.bounds)
  scope.addSubview(swatch)
  session.views[swatchId] = swatch
  snap.nodes[swatchId] = ExactSceneNode(node: swatchId, generation: 1, width: 80, height: 40)
  snap.keyframeAnims[swatchId] = ExactSceneKeyframeAnim(node: swatchId, flags: 1)
  snap.keyframeWires[swatchId] = Array(spinWire.utf8)
  session.syncMotionApply([swatchId])
  func firstColor() -> CGColor? {{
    let animation = swatch.layer.animation(forKey: "exact.keyframe.0.backgroundColor")
    return (animation as? CAKeyframeAnimation)?.values?.first as! CGColor?
  }}
  check(firstColor() == motion.packedCGColor(0xff0000ff), "the light animation did not start")
  func changeScope(_ style: UIUserInterfaceStyle) {{
    scope.overrideUserInterfaceStyle = style
    if #available(iOS 17, *) {{
      scope.updateTraitsIfNeeded()
      control.updateTraitsIfNeeded()
    }}
    check(control.traitCollection.userInterfaceStyle == style,
      "the control did not inherit the changed scope")
    var motionChanges = Set<UInt32>()
    session.refreshScopedPaint([btnId, swatchId], motion: &motionChanges)
    session.syncMotionApply(motionChanges)
  }}
  changeScope(.dark)
  check(paintLayer.paintedScheme == .dark,
    "the scoped repaint did not reach the retained button")
  check(paintLayer.backgroundColor != oldFill,
    "the model kept its original fill after a scoped repaint")
  check(paintLayer.animation(forKey: pressFillKey) == nil,
    "a release masked the scoped repaint")
  triggerEvent(control, .touchDown)
  let heldInDark = paintLayer.backgroundColor
  changeScope(.light)
  let lightPress = MotionHost.ensure(on: session).packedCGColor(0x224466ff)
  check(paintLayer.backgroundColor == lightPress && heldInDark != lightPress,
    "the repaint lost the held fill")
  triggerEvent(control, .touchCancel)
  session.layers[btnId] = nil
  triggerEvent(control, .touchDown)
  check(control.layer.backgroundColor == lightPress, "the direct press did not start")
  changeScope(.dark)
  check(control.layer.backgroundColor == heldInDark, "the direct press missed its new scope")
  check(firstColor() == motion.packedCGColor(0x00ff00ff), "the animation missed its new scope")
  triggerEvent(control, .touchCancel)
  session.layers[btnId] = paintLayer
  session.retireMotion(swatchId)
  session.views[swatchId] = nil
  session.addSubview(control)
  scope.removeFromSuperview()
  paintLayer.traitOwner = nil
  paintLayer.backgroundColor = oldFill

  triggerEvent(control, .touchDown)
  triggerEvent(control, .touchUpInside)
  paintLayer.backgroundColor = pressedFill
  drainTap()
  check(paintLayer.animation(forKey: pressFillKey) == nil,
    "a queued release resumed over a replacement model color")

  // Selection can move a plain button's background to its own paint layer.
  session.layers[btnId] = nil
  control.layer.backgroundColor = oldFill
  triggerEvent(control, .touchDown)
  triggerEvent(control, .touchUpInside)
  check(control.layer.animation(forKey: pressFillKey)?.speed == 0,
    "the plain button did not hold its fill")
  control.layer.backgroundColor = nil
  session.layers[btnId] = paintLayer
  session.syncMotionApply([btnId])
  check(control.layer.animation(forKey: pressFillKey) == nil,
    "the control kept painting over its new fill layer")
  drainTap()
  check(control.layer.animation(forKey: pressFillKey) == nil,
    "a queued fill returned to the plain button")
  paintLayer.backgroundColor = oldFill
  triggerEvent(control, .touchDown)
  triggerEvent(control, .touchUpInside)
  triggerEvent(control, .touchDown)
  drainTap()
  let secondPress = paintLayer.animation(forKey: pressFillKey) as? CABasicAnimation
  check(secondPress != nil && (secondPress?.toValue as! CGColor) == pressedFill,
    "a queued release masked the next press")
  triggerEvent(control, .touchCancel)
  paintLayer.speed = 1
  control.isEnabled = false
  session.syncMotionApply([btnId])
  triggerEvent(control, .touchDown)
  checkPressCurve(false)
  check(abs(control.alpha - 0.8) < 0.001, "disabled press changed opacity")
  control.isEnabled = true
  motion.reduceMotionOverride = true
  session.syncMotionApply([btnId])
  triggerEvent(control, .touchDown)
  checkPressCurve(false)
  check(abs(control.alpha - 0.4) < 0.001, "reduced press did not land instantly")
  triggerEvent(control, .touchUpInside)
  checkPressCurve(false)
  check(control.layer.animation(forKey: pressOpacityKey) == nil &&
    paintLayer.animation(forKey: pressFillKey) == nil, "reduced tap animated")
  motion.reduceMotionOverride = false

  // The box presenter writes all three model layers before motion sees the delta.
  let nextBox = ExactSceneTransform(
    node: btnId, tx: 0, ty: 0, tx_pct: 0, ty_pct: 0, tz: 0, angle: 45)
  for (current, next) in [(turned, Optional(nextBox)), (nextBox, nil)] {{
    triggerEvent(control, .touchDown)
    triggerEvent(control, .touchUpOutside)
    session.reapplyMotionTransforms(MockRevision(transforms: [current]))
    checkPressCurve(true)
    snap.transforms[btnId] = next
    let target = next == nil ? CATransform3DIdentity : CATransform3DMakeRotation(.pi / 4, 0, 0, 1)
    let delta = next.map {{ MockRevision(transforms: [$0]) }} ?? MockRevision(removals: [
      ExactSceneRemoval(key: UInt64(btnId), table: SceneTable.transform.rawValue)
    ])
    let layers = [control.layer, paintLayer, gesture.hostSession.shadow]
    for layer in layers {{ layer.transform = target }}
    session.reapplyMotionTransforms(delta)
    for layer in layers {{
      check(layer.animation(forKey: "exact.press.transform") == nil &&
        CATransform3DEqualToTransform(layer.transform, target), "release masked the new box pose")
    }}
    for layer in [control.layer, paintLayer] {{
      check(layer.animation(forKey: "exact.press.opacity") != nil,
        "a transform edit stopped the opacity release")
    }}
  }}

  // Removing the gesture can return to identity without publishing a box row.
  for (angle, alpha) in [(Float(0), 0.8), (45, 0.8), (0, 0.35)] {{
    session.gesture = gesture
    snap.gestures[btnId] = ExactSceneGesture(rotate: angle)
    gesture.values = [0, 0, 1, Double(angle), alpha, -1]
    gesture.sampleAndApply(now: CACurrentMediaTime())
    triggerEvent(control, .touchDown)
    triggerEvent(control, .touchUpOutside)
    checkPressCurve(true)
    snap.gestures.removeValue(forKey: btnId)
    gesture.close(returningTo: session)
    session.gesture = nil
    session.syncMotionApply([btnId])
    session.reapplyMotionTransforms(MockRevision(removals: [
      ExactSceneRemoval(key: UInt64(btnId), table: SceneTable.gesture.rawValue)
    ]))
    for layer in [control.layer, paintLayer, gesture.hostSession.shadow] {{
      check(CATransform3DIsIdentity(layer.transform) &&
        (layer.animation(forKey: "exact.press.transform") != nil) == (angle == 0),
        "wrong release curve after gesture removal at \(angle)")
    }}
    for layer in [control.layer, paintLayer] {{
      check((layer.animation(forKey: "exact.press.opacity") != nil) == (alpha == 0.8),
        "wrong opacity release after gesture removal at \(alpha)")
    }}
  }}
  session.gesture = gesture
  gesture.values = [7, 9, 2, -90, 0.8, -1]
  triggerEvent(control, .touchDown)
  let held = control.layer.transform
  check(abs(held.m12 + 1.9) < 0.001 && abs(held.m41 - 7) < 0.001,
    "the press scales the current gesture pose")
  gesture.sampleAndApply(now: 1)
  checkPressCurve(true)
  gesture.values[3] = 90
  gesture.sampleAndApply(now: 2)
  checkPressCurve(false)
  for layer in [control.layer, paintLayer] {{
    check(abs(layer.transform.m12 - 1.9) < 0.001 && abs(layer.opacity - 0.4) < 0.001,
      "a gesture sample lost a press channel")
  }}
  triggerEvent(control, .touchUpOutside)
  checkPressCurve(true)
  check(abs(control.layer.transform.m12 - 2) < 0.001 && abs(paintLayer.transform.m12 - 2) < 0.001,
    "release uses the latest gesture angle on both layers")
  check(abs((session.shadowTransforms[btnId]?.m12 ?? 0) - 2) < 0.001,
    "the shadow follows the gesture on release")
  gesture.values = [7, 9, 1, 0, 0.6, -1]
  gesture.sampleAndApply(now: 3)
  checkPressCurve(false)
  for layer in [control.layer, paintLayer] {{
    check(layer.animation(forKey: "exact.press.opacity") == nil, "release hid a moving gesture")
  }}

  // A sibling's display link samples this gesture even when only the angle changes.
  snap.keyframeAnims[btnId] = ExactSceneKeyframeAnim(node: btnId, flags: 1)
  snap.gestures[btnId] = ExactSceneGesture(tx: 7, ty: 9)
  snap.keyframeWires[btnId] = Array({hold_wire:?}.utf8)
  session.syncMotionApply([btnId])
  check(abs(control.layer.transform.m11 - 2) < 0.001 && abs(control.alpha - 0.55) < 0.001,
    "the forwards keyframe did not commit")
  func sampleHeld(_ angle: Double, _ scale: CGFloat, _ alpha: Float) {{
    gesture.values[3] = angle
    gesture.sampleAndApply(now: CACurrentMediaTime())
    for layer in [control.layer, paintLayer, gesture.hostSession.shadow] {{
      check(abs(layer.transform.m12 - scale) < 0.001 && layer.transform.m41 == 7,
        "gesture lost held scale or translation")
    }}
    check(abs(paintLayer.opacity - alpha) < 0.001 && abs(control.layer.opacity - alpha) < 0.001,
      "gesture lost held opacity")
  }}
  sampleHeld(90, 2, 0.55)
  triggerEvent(control, .touchDown)
  sampleHeld(-90, -1.9, 0.275)
  triggerEvent(control, .touchUpInside)
  let heldTap = control.layer.animation(forKey: pressScaleKey) as! CABasicAnimation
  check(abs((heldTap.fromValue as! NSValue).caTransform3DValue.m12 + 1.9) < 0.001 &&
    abs((heldTap.toValue as! NSValue).caTransform3DValue.m12 + 2) < 0.001,
    "tap lost the committed keyframe or the live gesture")
  sampleHeld(90, 2, 0.55)
  gesture.values[2] = 1.25
  session.syncMotionApply([btnId])
  sampleHeld(90, 2, 0.55)
  snap.gestures[btnId]?.scale = 1.5
  gesture.values[4] = 0.75
  snap.effects[btnId]?.opacity = 0.75
  session.syncMotionApply([btnId])
  // The target has changed before the spring can supply a new sample.
  sampleHeld(-90, -1.25, 0.75)
  gesture.values[2] = 1.5
  sampleHeld(-90, -1.5, 0.75)
  snap.gestures.removeValue(forKey: btnId)
  session.gesture = nil

  // The box and gesture encode the same angle with opposite signs.
  let box = ExactSceneTransform(
    node: btnId, tx: 0, ty: 0, tx_pct: 0, ty_pct: 0, tz: 0, angle: 45, axis_z: -1)
  snap.transforms[btnId] = box
  snap.keyframeWires[btnId] = Array({angle_wire:?}.utf8)
  func checkAngle(_ degrees: CGFloat, _ step: String) {{
    for layer in [control.layer, paintLayer] {{
      let t = layer.transform
      check(abs(t.m11 - cos(degrees * .pi / 180)) < 0.001 &&
        abs(t.m12 - sin(degrees * .pi / 180)) < 0.001, "held angle at \(step)")
    }}
  }}
  session.syncMotionApply([btnId])
  checkAngle(90, "commit")
  func attach() {{
    snap.transforms.removeValue(forKey: btnId)
    snap.gestures[btnId] = ExactSceneGesture(rotate: -45)
    session.gesture = gesture
    gesture.values = [0, 0, 1, -45, 0.75, -1]
    session.syncMotionApply([btnId])
    gesture.sampleAndApply(now: CACurrentMediaTime())
  }}
  attach()
  checkAngle(90, "attachment")
  gesture.values[3] = -10
  session.syncMotionApply([btnId])
  gesture.sampleAndApply(now: CACurrentMediaTime())
  checkAngle(90, "live sample")
  snap.gestures.removeValue(forKey: btnId)
  session.gesture = nil
  snap.transforms[btnId] = box
  session.reapplyMotionTransforms(MockRevision(transforms: [box]))
  checkAngle(90, "detachment")
  attach()
  snap.gestures[btnId]?.rotate = 30
  session.syncMotionApply([btnId])
  gesture.sampleAndApply(now: CACurrentMediaTime())
  checkAngle(-45, "start of spring")
  gesture.values[3] = 30
  gesture.sampleAndApply(now: CACurrentMediaTime())
  checkAngle(30, "authored change")
  snap.gestures.removeValue(forKey: btnId)
  session.gesture = nil
  session.pressShadows.removeValue(forKey: btnId)
  newShadow.removeFromSuperlayer()
  motion.reduceMotionOverride = nil
  snap.keyframeAnims.removeValue(forKey: btnId)
  snap.keyframeWires.removeValue(forKey: btnId)
"#
    )
}
