import UIKit

@main
final class App: UIResponder, UIApplicationDelegate {}

final class Scene: UIResponder, UIWindowSceneDelegate {
  var window: UIWindow?

  func scene(
    _ scene: UIScene, willConnectTo session: UISceneSession,
    options: UIScene.ConnectionOptions
  ) {
    guard let scene = scene as? UIWindowScene else { return }
    let window = TouchWindow(windowScene: scene)
    window.rootViewController = List()
    window.makeKeyAndVisible()
    self.window = window
  }
}

// Time the finger UIKit delivered, excluding stationary samples at either end.
private final class TouchWindow: UIWindow {
  override func sendEvent(_ event: UIEvent) {
    super.sendEvent(event)
    if let list = rootViewController as? List, let touch = event.allTouches?.first {
      list.record(touch, event)
    }
  }
}

private final class Focus: UILabel {
  override var canBecomeFirstResponder: Bool { true }
}

private final class ContentView: SceneBox {
  override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
    let hit = super.hitTest(point, with: event)
    return hit === self ? nil : hit
  }
}

private final class Readout: UILabel {
  weak var list: List?
  override var accessibilityValue: String? {
    get { list?.reading() }
    set {}
  }
}

private final class List: UIViewController, UIScrollViewDelegate {
  let mode = ProcessInfo.processInfo.arguments.first { ["list", "inset", "open", "content"].contains($0) } ?? "list"
  let host = SessionView()
  let scroll = SceneScroll()
  let contentView = ContentView()
  let note = Readout()
  let poses = UILabel()
  let toggle = UIButton(type: .system)
  let focus = Focus()
  let button = SceneControl()
  let ink = CALayer()
  var rows = [SceneBox]()
  var optedIn = true
  var presses = 0
  var onList = false
  var onButton = false
  var samples = [(p: CGPoint, time: TimeInterval)]()
  var sweeps = [[String: Any]]()
  var offsets = [CGPoint]()
  var nextSweep = 0.0

  var rowParent: UIView { mode == "content" ? contentView : scroll }
  var reach: CGFloat { optedIn && mode != "list" ? host.safeAreaInsets.right : 0 }
  var movesClip: Bool { mode == "content" && reach > 0 }

  override func loadView() { view = host }

  override func viewDidLoad() {
    super.viewDidLoad()
    UIDevice.current.beginGeneratingDeviceOrientationNotifications()
    host.backgroundColor = .white
    scroll.tag = 1
    scroll.host = host
    scroll.delegate = self
    host.addSubview(scroll)
    if mode == "content" { scroll.insertSubview(contentView, at: 0) }

    for i in 0..<40 {
      let row = SceneBox()
      let id = UInt32(3 + i)
      row.tag = Int(id)
      row.host = host
      host.snapshot?.nodes[id] = ExactSceneNode(node: id, flags: 0, frame: .zero)
      let label: UILabel = i == 0 ? focus : UILabel()
      label.text = "Row \(i)"
      label.textColor = .black
      label.frame = CGRect(x: 24, y: 0, width: 100, height: 64)
      row.addSubview(label)
      rowParent.addSubview(row)
      host.snapshot?.parents[id] = 1
      host.views[id] = row
      rows.append(row)
    }
    button.addAction(UIAction { [weak self] _ in self?.presses += 1 }, for: .touchUpInside)
    button.backgroundColor = .red
    rows[6].addSubview(button)
    ink.backgroundColor = UIColor.blue.cgColor
    suppressLayerActions(ink)
    rows[7].layer.addSublayer(ink)
    if mode != "content" { scroll.lowerBarContent() }

    note.list = self
    note.isAccessibilityElement = true
    note.accessibilityIdentifier = "readout"
    note.backgroundColor = .white
    note.textColor = .black
    host.addSubview(note)
    poses.isAccessibilityElement = true
    poses.textColor = .darkGray
    host.addSubview(poses)
    toggle.setTitle("Toggle inset", for: .normal)
    toggle.addAction(
      UIAction { [weak self] _ in
        self?.optedIn.toggle()
        self?.host.setNeedsLayout()
      }, for: .touchUpInside)
    host.addSubview(toggle)
    NotificationCenter.default.addObserver(
      self, selector: #selector(turn),
      name: UIDevice.orientationDidChangeNotification, object: nil)
  }

  @objc private func turn() { host.setNeedsLayout() }

  override func viewDidAppear(_ animated: Bool) {
    super.viewDidAppear(animated)
    _ = focus.becomeFirstResponder()
  }

  override func viewDidLayoutSubviews() {
    super.viewDidLayoutSubviews()
    let margin = host.safeAreaInsets
    let b = host.bounds
    let w = b.width - margin.right
    scroll.frame = CGRect(x: 0, y: 0, width: w, height: b.height)
    scroll.contentSize = CGSize(width: w, height: 40 * 64)
    for (i, row) in rows.enumerated() {
      row.frame = CGRect(x: 0, y: CGFloat(i * 64), width: w, height: 64)
    }
    button.frame = CGRect(x: w - 32, y: 8, width: 64, height: 48)
    ink.frame = button.frame

    scroll.automaticallyAdjustsScrollIndicatorInsets = reach == 0
    scroll.verticalScrollIndicatorInsets = UIEdgeInsets(top: 0, left: 0, bottom: 0, right: -reach)
    let clip = ExactSceneClipRect(width: Float(w), height: Float(b.height))
    host.snapshot?.clips[1] = movesClip || (mode == "open" && reach > 0) ? nil : clip
    host.snapshot?.clips[2] = movesClip ? clip : nil
    host.clip(1, scroll)
    placeContentView()
    if mode == "content" { host.clip(2, contentView) }
    note.text = "\(mode) · \(Int(w)) pt list · \(Int(reach)) pt inset"
    note.frame = CGRect(x: 144, y: margin.top, width: 340, height: 28)
    if let pose = host.window?.windowScene?.effectiveGeometry.interfaceOrientation {
      let size = "\(Int(b.width))-\(Int(b.height))"
      let right = pose.isLandscape ? "-right-\(Int(margin.right))" : ""
      poses.accessibilityIdentifier =
        "\(pose.rawValue)-\(size)\(right)-held-\(UIDevice.current.orientation.rawValue)"
      poses.text = size
    }
    poses.frame = note.frame.offsetBy(dx: 0, dy: 30)
    toggle.frame = CGRect(x: 144, y: margin.top + 64, width: 140, height: 48)
  }

  private func placeContentView() {
    if mode != "content" { return }
    // Keep scene coordinates unchanged as the clip follows the viewport.
    let rect = movesClip ? scroll.bounds : CGRect(origin: .zero, size: scroll.contentSize)
    contentView.bounds = rect
    contentView.center = CGPoint(x: rect.midX, y: rect.midY)
  }

  func scrollViewDidScroll(_ scrollView: UIScrollView) {
    if movesClip {
      placeContentView()
      if contentView.layer.mask != nil { host.clip(2, contentView) }
    }
    offsets.append(scrollView.contentOffset)
  }

  func record(_ touch: UITouch, _ event: UIEvent) {
    if touch.phase == .began {
      samples.removeAll()
      sweeps.removeAll()
      offsets = [scroll.contentOffset]
      onButton = touch.view === button
      onList = touch.view?.isDescendant(of: scroll) == true
      nextSweep = 0
    }
    for t in event.coalescedTouches(for: touch) ?? [touch] {
      samples.append((t.location(in: host), t.timestamp))
    }
    if host.safeAreaInsets.right == 84 && touch.timestamp >= nextSweep {
      nextSweep = touch.timestamp + 0.2
      let start = ProcessInfo.processInfo.systemUptime
      var points = [[Int]]()
      var count = 0
      for x in [872, 905, 946] {
        for y in stride(from: 1, to: Int(host.bounds.height), by: 24) {
          let hit = host.hitTest(CGPoint(x: x, y: y), with: event)
          if hit?.isDescendant(of: scroll) == true { points.append([x, y]) }
          count += 1
        }
      }
      sweeps.append([
        "gutterTargets": points, "count": count, "dragging": scroll.isDragging,
        "seconds": [start, ProcessInfo.processInfo.systemUptime],
      ])
    }
  }

  func reading() -> String? {
    func xy(_ p: CGPoint) -> [Double] { [Double(p.x), Double(p.y)] }
    func rect(_ r: CGRect) -> [Double] { xy(r.origin) + [Double(r.width), Double(r.height)] }
    var result: [String: Any] = [
      "mode": mode, "focused": focus.isFirstResponder, "presses": presses, "onList": onList,
      "onButton": onButton, "frame": rect(scroll.frame), "poses": poses.accessibilityIdentifier ?? "",
      "content": rect(CGRect(origin: .zero, size: scroll.contentSize)),
      "widths": rows.map { Double($0.bounds.width) }, "offset": xy(scroll.contentOffset),
      "button": rect(host.convert(button.bounds, from: button)),
      "inset": Double(scroll.verticalScrollIndicatorInsets.right),
      "automatic": scroll.automaticallyAdjustsScrollIndicatorInsets,
      "offsets": offsets.map(xy), "sweeps": sweeps, "uptime": ProcessInfo.processInfo.systemUptime,
    ]
    if let a = samples.first, let b = samples.last {
      let start = samples.prefix(while: { $0.p == a.p }).last ?? a
      let stop = samples.first { $0.p == b.p } ?? b
      result["touch"] = [
        "from": xy(a.p), "to": xy(b.p), "began": a.time, "ended": b.time,
        "moving": stop.time - start.time, "count": samples.count,
      ] as [String: Any]
    }
    let data = try? JSONSerialization.data(withJSONObject: result)
    return data.map { String(decoding: $0, as: UTF8.self) }
  }
}
