import UIKit

@MainActor
func capturedInputChecks(_ container: UIView, frame: CGRect) async {
  var failures: [String] = []
  var observations: [String: Any] = [:]
  do {
    try await checkShown(
      "press", in: container, frame: frame, failures: &failures, observations: &observations)
    #if FIELD
      try await checkShown(
        "text", in: container, frame: frame, failures: &failures, observations: &observations)
    #endif
    #if IMAGES
      try await checkImagePress(in: container, frame: frame, failures: &failures)
    #endif
    #if CLOCK
      for timing in PressTiming.allCases {
        try await checkPressTiming(timing, in: container, frame: frame, failures: &failures)
      }
      try await checkEmptyPress(in: container, frame: frame, failures: &failures)
      try await checkNestedTakes(in: container, frame: frame, failures: &failures)
      try await checkLinkMenu(in: container, frame: frame, failures: &failures)
      try await checkClock(
        in: container, frame: frame, failures: &failures, observations: &observations)
      try await checkLiveClock(
        in: container, frame: frame, failures: &failures, observations: &observations)
    #endif
  } catch {
    failures.append((error as NSError).domain)
  }
  let directory = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
  let path = directory.appendingPathComponent("captured-inputs.json")
  try! JSONSerialization.data(withJSONObject: [
    "failures": failures, "observations": observations,
  ]).write(to: path, options: .atomic)
}

private struct ShownCallback {
  var target: ExactSceneTarget
  let send: (SessionView, inout ExactSceneTarget) -> Void

  func deliver(to host: SessionView) {
    var target = target
    send(host, &target)
  }
}

@MainActor
private func testHost(in container: UIView, frame: CGRect) -> SessionView {
  let host = SessionView(frame: frame, identity: 2)
  container.addSubview(host)
  return host
}

@MainActor
private func settle(_ host: SessionView) async throws {
  let until = DispatchTime.now() + .seconds(2)
  repeat {
    try await Task.sleep(nanoseconds: 20_000_000)
    #if FIELD || CAPTURED_SHOWN
      if host.postedRuns != 0 { continue }
    #endif
    if let snapshot = host.snapshot, snapshot.header.revision != 0,
      host.acknowledgement == nil
    {
      return
    }
  } while DispatchTime.now() < until
  throw NSError(domain: "UIKit did not acknowledge the fixture", code: 1)
}

private func state(_ view: SessionView) throws -> (turns: Int, revision: UInt64, presses: Int) {
  guard let raw = view.session, let snapshot = view.snapshot else {
    throw NSError(domain: "missing fixture session or snapshot", code: 1)
  }
  let bytes = Array(#"{"inspect":true}"#.utf8)
  let text = bytes.withUnsafeBufferPointer { b in
    stringBytes { exact_session_drive(raw, b.baseAddress, b.count, $0) }
  }
  let value = try JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: Any]
  guard let turns = value?["turns"] as? [[String: Any]] else {
    throw NSError(domain: "missing fixture turns", code: 1)
  }
  let presses = turns.filter { turn in
    let event = (turn["cause"] as? [String: Any])?["Event"] as? [String: Any]
    let shown = event?["Shown"] as? [String: Any]
    return event?["Press"] != nil || (shown?["input"] as? [String: Any])?["Press"] != nil
  }
  return (turns.count, snapshot.header.revision, presses.count)
}

private func target(_ host: SessionView, kind: String) throws -> ExactSceneTarget {
  guard let shown = host.snapshot,
    let node = shown.nodes.first(where: {
      $0.flags & (kind == "press" ? SceneFlag.pressable : SceneFlag.editable) != 0
    })
  else {
    throw NSError(domain: "the presented fixture has no \(kind) target", code: 1)
  }
  return ExactSceneTarget(
    revision: shown.header.revision, node: node.node, generation: node.generation)
}

private func hold(_ host: SessionView, kind: String) throws -> ShownCallback {
  let target = try target(host, kind: kind)
  guard let shown = host.snapshot?.shown(target) else {
    throw NSError(domain: "the publication did not retain its shown identity", code: 1)
  }
  return ShownCallback(target: target) { destination, _ in
    let relabelled =
      CommandLine.arguments.contains("--relabel-shown")
      ? destination.snapshot?.shown(target) : nil
    let input = relabelled ?? shown
    if kind == "press" {
      destination.deliverPress(input)
      return
    }
    #if FIELD
      destination.deliverText(input, "old callback", capture: FieldCapture())
    #endif
  }
}

@MainActor
private func checkShown(
  _ kind: String, in container: UIView, frame: CGRect,
  failures: inout [String], observations: inout [String: Any]
) async throws {
  let first = testHost(in: container, frame: frame)
  try await settle(first)
  #if CLOCK
    _ = try await arm(first)
  #endif
  let old = try hold(first, kind: kind)
  first.dispose()
  first.removeFromSuperview()
  let current = testHost(in: container, frame: frame)
  defer {
    current.dispose()
    current.removeFromSuperview()
  }
  try await settle(current)
  #if CLOCK
    let held = try await arm(current)
  #endif
  let now = try target(current, kind: kind)
  guard old.target.revision == now.revision, old.target.node == now.node,
    old.target.generation == now.generation
  else {
    throw NSError(
      domain: "the reopened \(kind) fixture did not alias its displayed target", code: 1)
  }
  let before = try state(current)
  old.deliver(to: current)
  try await settle(current)
  let after = try state(current)
  if before.turns != after.turns || before.revision != after.revision {
    failures.append("reopened \(kind) delivered the old callback")
  }
  if current.failure?.superview != nil { failures.append("reopened \(kind) displayed a refusal") }
  #if CLOCK
    if current.wake.arm !== held { failures.append("reopened \(kind) replaced the current arm") }
  #endif
  observations["stale-\(kind)"] = [
    after.turns - before.turns, Int(after.revision) - Int(before.revision),
  ]

  // A seeded admission can remove the field. The stale-effect check above has already refused it.
  guard before.turns == after.turns, before.revision == after.revision else { return }
  let admitted = try target(current, kind: kind)
  guard let control = current.views[admitted.node] as? UIControl else {
    throw NSError(domain: "the presented \(kind) target has no UIKit control", code: 1)
  }
  if kind == "press" {
    control.sendActions(for: .touchUpInside)
  } else if let field = control as? UITextField {
    field.text = "current callback"
    field.sendActions(for: .editingChanged)
  }
  try await settle(current)
  let recovered = try state(current)
  observations["current-\(kind)"] = [
    recovered.turns - after.turns, Int(recovered.revision) - Int(after.revision),
  ]
  if recovered.turns != after.turns + 1 || recovered.revision != after.revision + 1
    || current.failure?.superview != nil
  {
    failures.append(
      "current \(kind) did not publish exactly once in the session that refused the stale callback")
  }
  #if IMAGES
    if !current.snapshot!.nodes.contains(where: {
      current.snapshot?.text($0.node) == "Opened: true"
    }) {
      failures.append("current image press did not show its accepted state")
    }
  #else
    if kind == "press", current.views.values.contains(where: { $0 is UITextField }) {
      failures.append("current press kept the search field visible")
    }
    if kind == "text",
      current.snapshot?.text(admitted.node) != "current callback"
        || (control as? UITextField)?.text != "current callback"
    {
      failures.append("current text did not reach the shown field")
    }
  #endif
}

@MainActor
private func runCallbacks(holding frame: CFRunLoopObserver) async {
  CFRunLoopRemoveObserver(CFRunLoopGetMain(), frame, .commonModes)
  defer { CFRunLoopAddObserver(CFRunLoopGetMain(), frame, .commonModes) }
  await withCheckedContinuation { done in
    DispatchQueue.main.async { done.resume() }
  }
}

#if IMAGES
  @MainActor
  private func checkImagePress(
    in container: UIView, frame: CGRect, failures: inout [String]
  ) async throws {
    let host = testHost(in: container, frame: frame)
    defer {
      host.dispose()
      host.removeFromSuperview()
    }
    try await settle(host)
    guard let raw = host.session,
      let first = try host.snapshot?.shown(target(host, kind: "press"))
    else { throw NSError(domain: "missing image button", code: 1) }
    let before = try state(host)
    var released: [Bool] = []
    host.deliverPress(first) { released.append($0) }
    guard exact_session_has_posted_run(raw, 1),
      exact_session_resize(
        raw, Float(host.viewport.width - 1), Float(host.viewport.height), host.font)
    else { throw NSError(domain: "could not resize after posting the image tap", code: 1) }
    host.take()
    guard let held = host.acknowledgement, let scene = host.snapshot else {
      throw NSError(domain: "image resize did not publish", code: 1)
    }
    // The image companion parks the tap through resize. The core host drains it.
    let opened = scene.nodes.contains(where: { scene.text($0.node) == "Opened: true" })
    if exact_session_has_posted_run(raw, 1) == opened {
      failures.append("image queue disagrees with the visible result of resize")
    }
    await runCallbacks(holding: held)
    if released != [opened] || host.acknowledgement !== held || host.postedRuns != 0
      || host.settledRuns != 0
    {
      failures.append("image opened \(opened) on resize and released \(released)")
    }
    try await settle(host)
    guard let shown = host.snapshot, try state(host).presses == before.presses + 1,
      shown.nodes.contains(where: { shown.text($0.node) == "Opened: true" })
    else { throw NSError(domain: "the image tap did not open the image once", code: 1) }
  }
#endif

#if CLOCK
  private enum PressTiming: String, CaseIterable {
    case afterApply, duringApply, whileHeld, wake, scroll, callbackTake, idle, pair
    case staleGeneration, staleMenu
  }

  private final class RemovalProbe: UIView {
    var removed: (() -> Void)?
    override func didMoveToWindow() {
      super.didMoveToWindow()
      if window == nil { removed?() }
    }
  }

  @MainActor
  private func checkPressTiming(
    _ timing: PressTiming, in container: UIView, frame: CGRect, failures: inout [String]
  ) async throws {
    let host = testHost(in: container, frame: frame)
    defer {
      host.dispose()
      host.removeFromSuperview()
    }
    try await settle(host)
    let wake = timing == .wake ? try await arm(host) : nil
    let button = try target(host, kind: "press")
    let search = try target(host, kind: "text")
    guard let raw = host.session, var first = host.snapshot?.shown(button),
      let field = host.views[search.node] as? UITextField, field.window != nil
    else { throw NSError(domain: "missing search controls before resize", code: 1) }
    let width = Float(host.viewport.width)
    func resize(_ w: Float) -> Bool {
      exact_session_resize(raw, w, Float(host.viewport.height), host.font)
    }
    var released: [Bool] = []
    func tap(_ shown: ShownTarget) { host.deliverPress(shown) { released.append($0) } }
    let stale = timing == .staleGeneration || timing == .staleMenu
    if stale { first.target.generation &+= 1 }
    let before = try state(host)
    if timing == .staleMenu {
      var queued = false
      let menu: UInt64 = 1
      guard
        exact_session_native(
          raw, &first.target, first.authority.raw, SceneNativeEvent.contextmenu.rawValue, menu,
          nil, 0, &queued), queued
      else { throw NSError(domain: "stale menu did not queue", code: 1) }
      host.runPosted(shown: true, menu: menu) { released.append($0) }
    } else {
      tap(first)
      if timing == .pair { tap(first) }
    }
    guard exact_session_has_posted_run(raw, timing == .pair ? 2 : 1) else {
      throw NSError(domain: "first tap did not queue", code: 1)
    }
    if timing == .callbackTake {
      field.text = "pending edit"
      field.sendActions(for: .editingChanged)
      guard exact_session_has_posted_run(raw, 2), !host.dirtyFields.isEmpty else {
        throw NSError(domain: "missing the edit behind the tap", code: 1)
      }
    }
    if let wake {
      fixtureUptime.withValue(wake.due) { host.wake.fire(host, wake, now: wake.due) }
    } else if timing == .scroll {
      guard let scene = host.snapshot,
        let list = scene.nodes.first(where: { host.views[$0.node] is UIScrollView })
      else { throw NSError(domain: "missing list for scroll", code: 1) }
      let h = scene.header
      var target = ExactSceneTarget(
        revision: h.revision, node: list.node, generation: list.generation)
      guard exact_session_scrolled(raw, h.session, h.generation, &target, 12, 60, true) else {
        throw NSError(domain: host.sessionError(), code: 1)
      }
    } else if !resize(width - 1) {
      throw NSError(domain: host.sessionError(), code: 1)
    }
    guard !exact_session_has_posted_run(raw, 1) else {
      throw NSError(domain: "first tap still queued after \(timing.rawValue)", code: 1)
    }
    if timing == .callbackTake || timing == .idle {
      // A viewport report can drain inputs without taking the resulting frame.
      try await settle(host)
      let after = try state(host)
      if released != [true] || host.settledRuns != 0 || field.window != nil
        || after.revision == before.revision || after.presses != before.presses + 1
      {
        failures.append("tap published by its callback released \(released)")
      }
      return
    }

    var drainedDuringApply = false
    let probe = RemovalProbe()
    if timing == .duringApply {
      // UIKit can report a new viewport synchronously while applying the first tap.
      field.addSubview(probe)
      probe.removed = {
        drainedDuringApply =
          exact_session_has_posted_run(raw, 1) && resize(width - 2)
          && !exact_session_has_posted_run(raw, 1)
      }
      tap(first)
    }
    if wake == nil { host.take() }
    probe.removed = nil
    guard let held = host.acknowledgement, drainedDuringApply == (timing == .duringApply),
      host.views.values.contains(where: { $0 is UITextField }) == stale
    else { throw NSError(domain: "wrong search state or drain during \(timing.rawValue)", code: 1) }
    if !stale && timing != .duringApply {
      guard let next = try host.snapshot?.shown(target(host, kind: "press")) else {
        throw NSError(domain: "missing second press after \(timing.rawValue)", code: 1)
      }
      tap(next)
      if timing == .whileHeld {
        guard resize(width - 2), !exact_session_has_posted_run(raw, 1) else {
          throw NSError(domain: "held resize did not drain the second tap", code: 1)
        }
        host.take()
      }
    }
    await runCallbacks(holding: held)
    let presses = try state(host).presses - before.presses
    let expected: [Bool]
    switch timing {
    case .staleGeneration: expected = [true]
    case .staleMenu: expected = [false]
    case .pair: expected = [true, true, false]
    default: expected = [true, false]
    }
    if presses != (stale ? 0 : expected.count) || released != expected
      || host.acknowledgement !== held || host.postedRuns != 0 || host.settledRuns != 0
    {
      failures.append("\(timing.rawValue) delivered \(presses) presses and released \(released)")
    }
    try await settle(host)
  }

  @MainActor
  private func checkEmptyPress(in container: UIView, frame: CGRect, failures: inout [String])
    async throws
  {
    let host = testHost(in: container, frame: frame)
    defer {
      host.dispose()
      host.removeFromSuperview()
    }
    try await settle(host)
    try hold(host, kind: "press").deliver(to: host)
    try await settle(host)
    guard let raw = host.session,
      let next = try host.snapshot?.shown(target(host, kind: "press"))
    else { throw NSError(domain: "missing button for the empty press", code: 1) }
    var result: [Bool] = []
    host.deliverPress(next) { result.append($0) }
    var recorded = false
    var delivered = false
    guard exact_session_run_shown_with_delivery(raw, &recorded, &delivered), delivered else {
      throw NSError(domain: "second close press did not reach the app", code: 1)
    }
    host.take()
    guard host.acknowledgement == nil, host.sessionError().isEmpty else {
      throw NSError(domain: "closing an already closed field produced a frame or error", code: 1)
    }
    try await settle(host)
    if result != [true] || host.settledRuns != 0 {
      failures.append("empty press released \(result)")
    }
  }

  private let rejectApply = TaskLocal<SessionView?>(wrappedValue: nil)
  private let onCommand = TaskLocal<(@MainActor @Sendable (SessionView) -> Void)?>(
    wrappedValue: nil)

  @MainActor
  func withHatchApply<T>(_ host: SessionView, _ body: () throws -> [T]) throws -> [T] {
    if rejectApply.get() === host {
      host.take()
      throw NSError(domain: "fixture refused the revision", code: 1)
    }
    return try body()
  }

  @MainActor
  func completeModuleCommands(_ host: SessionView, _ accepted: Bool) {
    if accepted { onCommand.get()?(host) }
  }

  @MainActor
  private func checkNestedTakes(in container: UIView, frame: CGRect, failures: inout [String])
    async throws
  {
    for refused in [true, false] {
      let host = testHost(in: container, frame: frame)
      defer {
        host.dispose()
        host.removeFromSuperview()
      }
      try await settle(host)
      guard let raw = host.session,
        let button = try host.snapshot?.shown(target(host, kind: "press"))
      else { throw NSError(domain: "missing button for nested take", code: 1) }
      let before = try state(host)
      var result: [Bool] = []
      var drained = false
      var acceptedCommands = 0
      let publish: @MainActor @Sendable () -> Void = {
        host.deliverPress(button) { result.append($0) }
        drained =
          exact_session_has_posted_run(raw, 1)
          && exact_session_resize(
            raw, Float(host.viewport.width - 1), Float(host.viewport.height), host.font)
          && !exact_session_has_posted_run(raw, 1)
        if drained {
          onCommand.withValue({ if $0 === host { acceptedCommands += 1 } }) { host.take() }
        }
      }
      if refused {
        // Refuse the incremental frame and its whole retry. A blocked take also returns no rows.
        rejectApply.withValue(host, operation: publish)
        onCommand.withValue({ if $0 === host { acceptedCommands += 1 } }) { host.take() }
        if acceptedCommands != 0 {
          failures.append("blocked takes accepted \(acceptedCommands) commands")
        }
      } else {
        // A native command can publish a new frame before the empty take returns.
        onCommand.withValue({ if $0 === host { publish() } }) { host.take() }
      }
      if let frame = host.acknowledgement {
        await runCallbacks(holding: frame)
      } else {
        try await settle(host)
      }
      let after = try state(host)
      if !drained || after.presses != before.presses + 1 || result != [!refused]
        || (host.failure != nil) != refused || (after.revision == before.revision) != refused
        || host.views.values.contains(where: { $0 is UITextField }) != refused
        || host.postedRuns != 0 || host.settledRuns != 0
      {
        failures.append("nested take with refusal \(refused) released \(result)")
      }
    }
  }

  @MainActor
  private func checkLinkMenu(in container: UIView, frame: CGRect, failures: inout [String])
    async throws
  {
    let host = testHost(in: container, frame: frame)
    defer {
      host.dispose()
      host.removeFromSuperview()
    }
    try await settle(host)
    guard let raw = host.session,
      let menu = host.views.values.flatMap(\.interactions).compactMap({ $0 as? LinkMenu }).first
    else { throw NSError(domain: "missing link menu", code: 1) }
    var titles: [[String]] = []
    func open() throws {
      guard let show = menu.provider(host) else {
        throw NSError(domain: "link menu lost its provider", code: 1)
      }
      show { titles.append($0.map(\.title)) }
      guard exact_session_has_posted_run(raw, 1) else {
        throw NSError(domain: "menu did not queue", code: 1)
      }
    }
    // Resize consumes the first aim. Its new title is visible before layout acknowledges it.
    try open()
    guard
      exact_session_resize(
        raw, Float(host.viewport.width - 1), Float(host.viewport.height), host.font),
      !exact_session_has_posted_run(raw, 1)
    else { throw NSError(domain: "resize did not consume the menu", code: 1) }
    host.take()
    guard let frame = host.acknowledgement else {
      throw NSError(domain: "menu did not publish", code: 1)
    }
    await runCallbacks(holding: frame)
    if titles != [["After"]] || host.acknowledgement !== frame {
      failures.append("held menu returned \(titles)")
    }
    try await settle(host)
    let applied = try state(host)
    try open()
    try await settle(host)
    let repeated = try state(host)
    if titles != [["After"], ["After"]] || repeated.revision != applied.revision
      || repeated.turns != applied.turns + 1 || host.failure != nil
    {
      failures.append("unchanged menu returned \(titles)")
    }
    guard exact_session_live_clock(raw, { fixtureUptime.get() }) else {
      throw NSError(domain: "menu recovery needs a live clock", code: 1)
    }
    for transform in [false, true] {
      titles.removeAll()
      let before = try state(host)
      try open()
      try await settle(host)
      let failed = try state(host)
      if titles != [[]] || failed.revision != before.revision
        || failed.turns != before.turns + 1 || host.failure?.text?.contains("relative") != true
        || host.postedRuns != 0 || host.settledRuns != 0
      {
        failures.append("refused menu returned \(titles)")
      }
      guard let arm = host.wake.arm else {
        throw NSError(domain: "menu recovery did not arm", code: 1)
      }
      fixtureUptime.withValue(arm.due) { host.wake.fire(host, arm, now: arm.due) }
      try await settle(host)
      let repaired = try state(host)
      if (repaired.revision != failed.revision) != transform || repaired.turns != failed.turns + 1
        || host.failure != nil
      {
        failures.append("menu repair left a stale frame or error, transform \(transform)")
      }
      try open()
      try await settle(host)
      let recovered = try state(host)
      if titles != [[], ["After"]] || recovered.turns != repaired.turns + 1
        || recovered.revision != repaired.revision || host.failure != nil || host.postedRuns != 0
        || host.settledRuns != 0
      {
        failures.append("repaired menu returned \(titles)")
      }
    }
  }

  private let fixtureUptime = TaskLocal<Double>(wrappedValue: 1_000_000_000_000)

  @MainActor
  private func arm(_ host: SessionView) async throws -> WakeArm {
    let fieldTarget = try target(host, kind: "text")
    guard let session = host.session, let field = host.views[fieldTarget.node] as? UITextField,
      exact_session_live_clock(session, { fixtureUptime.get() })
    else {
      throw NSError(domain: "the clock fixture needs a live search field", code: 1)
    }
    field.text = "arm"
    field.sendActions(for: .editingChanged)
    try await settle(host)
    guard let arm = host.wake.arm else {
      throw NSError(domain: "the first native source was not armed", code: 1)
    }
    return arm
  }

  @MainActor
  private func checkClock(
    in container: UIView, frame: CGRect,
    failures: inout [String], observations: inout [String: Any]
  ) async throws {
    let host = testHost(in: container, frame: frame)
    defer {
      host.dispose()
      host.removeFromSuperview()
    }
    try await settle(host)
    let old = try await arm(host)
    guard let session = host.session, let oldSource = host.wake.timer,
      let oldHandler = host.wake.installedHandler,
      exact_session_live_clock(session, { fixtureUptime.get() })
    else {
      throw NSError(domain: "the clock fixture could not retire the first source", code: 1)
    }
    host.wake.rearm(host)
    guard let replacement = host.wake.arm, let source = host.wake.timer,
      replacement.due == old.due, oldSource !== source,
      !exact_armed_deadline_same(old.raw, replacement.raw)
    else {
      throw NSError(domain: "equal-time re-arm did not install a new source", code: 1)
    }
    let edit = try target(host, kind: "text")
    guard let shown = host.snapshot?.shown(edit) else {
      throw NSError(domain: "the queued edit has no shown authority", code: 1)
    }
    var aimed = edit
    var queued = false
    let accepted = Array("arm".utf8).withUnsafeBufferPointer {
      exact_session_text(session, &aimed, shown.authority.raw, $0.baseAddress, $0.count, &queued)
    }
    guard accepted, queued else { throw NSError(domain: "the edit was not queued", code: 1) }
    let before = try state(host)
    let wakes = host.wake.wakes
    oldHandler()
    let stale = try state(host)
    observations["stale-wake"] = [
      stale.turns - before.turns, Int(stale.revision) - Int(before.revision),
    ]
    if stale.turns != before.turns || stale.revision != before.revision
      || host.wake.wakes != wakes || host.wake.arm !== replacement || host.wake.timer !== source
    {
      failures.append("equal-time re-arm delivered the old wake")
      return
    }
    if host.failure?.superview != nil { failures.append("the stale wake displayed a refusal") }

    var ran = false
    guard exact_session_run_shown(session, &ran), ran,
      try state(host).turns == stale.turns + 1
    else {
      throw NSError(
        domain: "the edit did not remain in the queue after the retired callback", code: 1)
    }
    // A recorded edit can retire its engine arm. Read the new authority before firing.
    host.take()
    guard let currentArm = host.wake.arm else {
      throw NSError(domain: "the pending deadline disappeared after the edit", code: 1)
    }
    let beforeWake = try state(host)
    // The engine caps a wake at the live clock sample, even with an explicit deadline.
    fixtureUptime.withValue(currentArm.due) {
      host.wake.fire(host, currentArm, now: currentArm.due)
      host.wake.fire(host, currentArm, now: currentArm.due)
    }
    let current = try state(host)
    observations["current-wake"] = host.wake.wakes - wakes
    if current.turns != beforeWake.turns + 1 || host.wake.wakes != wakes + 1 {
      failures.append("the current arm did not fire exactly once")
    }
  }

  @MainActor
  private func checkLiveClock(
    in container: UIView, frame: CGRect,
    failures: inout [String], observations: inout [String: Any]
  ) async throws {
    let host = testHost(in: container, frame: frame)
    defer {
      host.dispose()
      host.removeFromSuperview()
    }
    try await settle(host)
    let fieldTarget = try target(host, kind: "text")
    guard let field = host.views[fieldTarget.node] as? UITextField else {
      throw NSError(domain: "the live clock fixture requires a presented field", code: 1)
    }
    let before = try state(host)
    let wakes = host.wake.wakes
    field.text = "live callback"
    field.sendActions(for: .editingChanged)
    let until = DispatchTime.now() + .seconds(2)
    while host.wake.wakes == wakes && DispatchTime.now() < until {
      try await Task.sleep(nanoseconds: 20_000_000)
    }
    try await settle(host)
    let after = try state(host)
    observations["live-wake"] = host.wake.wakes - wakes
    if host.wake.wakes != wakes + 1 || after.turns != before.turns + 2
      || host.wake.timer != nil || host.failure?.superview != nil
    {
      failures.append("the platform clock did not run a single wake after the edit")
    }
  }
#endif
