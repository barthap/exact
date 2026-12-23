import ObjectiveC
import UIKit

/// Keep outgoing edges through an interactive pop. Reset authored overrides
/// when the row retires or the host reuses a view (LLP 1172.002 E7).
@MainActor
final class ScrollEdgeHost {
  private struct Applied: Equatable {
    let scroll: ObjectIdentifier
    let rtl: Bool
    let effect, soft, hard, hidden: UInt32

    @MainActor init(_ view: UIScrollView, _ row: ExactSceneScrollEdge? = nil, automatic: UInt32 = 0) {
      scroll = ObjectIdentifier(view)
      rtl = view.effectiveUserInterfaceLayoutDirection == .rightToLeft
      let uniform = row?.effect ?? 0
      effect = uniform == 0 ? automatic : uniform
      soft = row?.soft ?? 0
      hard = row?.hard ?? 0
      hidden = row?.hidden ?? 0
    }
    @MainActor func apply(to scroll: UIScrollView) {
      guard #available(iOS 26.0, *) else { return }
      func set(_ edge: UIScrollEdgeEffect, _ physical: UInt32, _ logical: UInt32 = 0) {
        // A direction-relative style takes precedence over the physical side.
        let bit = (soft | hard) & logical == 0 ? physical : logical
        let style: UIScrollEdgeEffect.Style =
          hard & bit != 0 || effect == 2
          ? .hard : (soft & bit != 0 || effect == 1 ? .soft : .automatic)
        let hide = effect == 3 || hidden & (physical | logical) != 0
        if edge.style != style { edge.style = style }
        if edge.isHidden != hide { edge.isHidden = hide }
      }
      set(scroll.topEdgeEffect, 1)
      set(scroll.rightEdgeEffect, 2, rtl ? 16 : 32)
      set(scroll.bottomEdgeEffect, 4)
      set(scroll.leftEdgeEffect, 8, rtl ? 32 : 16)
    }
  }
  private var active: [UInt32: Applied] = [:]
  private var automatic: UInt32 = 0
  private static let token = NSObject()
  private static let key = UnsafeRawPointer(Unmanaged.passUnretained(token).toOpaque())

  static func attached(to view: SessionView) -> ScrollEdgeHost? {
    objc_getAssociatedObject(view, key) as? ScrollEdgeHost
  }
  static func ensure(on view: SessionView) -> ScrollEdgeHost {
    if let existing = attached(to: view) { return existing }
    let host = ScrollEdgeHost()
    objc_setAssociatedObject(view, key, host, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return host
  }
  /// Call before opening a session to use UIKit's soft effect on its automatic edges.
  static func useSoftDefaults(on view: SessionView) { ensure(on: view).automatic = 1 }

  static func detach(from view: SessionView) {
    guard let host = attached(to: view) else { return }
    for id in host.active.keys { resetEffects(on: view.views[id]) }
    host.active.removeAll()
    objc_setAssociatedObject(view, key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }
  private static func scrollView(for view: UIView?) -> UIScrollView? {
    guard let scroll = view as? UIScrollView, !(scroll is UITextView) else { return nil }
    return scroll
  }

  private static func resetEffects(on view: UIView?) {
    guard let scroll = scrollView(for: view) else { return }
    Applied(scroll).apply(to: scroll)
  }
  func isTracking(_ id: UInt32) -> Bool { active[id] != nil }

  static func sync(_ id: UInt32, on session: SessionView) {
    guard let scroll = scrollView(for: session.views[id]) else {
      attached(to: session)?.retire(id, nil, keepingDisplay: true)
      return
    }
    let row: ExactSceneScrollEdge? = session.snapshot?.row(id, .scrolledge)
    guard let host = row == nil ? attached(to: session) : ensure(on: session) else { return }
    guard row != nil || host.automatic != 0 else {
      host.retire(id, scroll, keepingDisplay: false)
      return
    }
    let next = Applied(scroll, row, automatic: host.automatic)
    if host.active[id] == next { return }
    host.active[id] = next
    next.apply(to: scroll)
  }
  func retire(_ id: UInt32, _ view: UIView?, keepingDisplay: Bool) {
    if !active.isEmpty, active.removeValue(forKey: id) != nil, !keepingDisplay { Self.resetEffects(on: view) }
  }
  func resetRecycled(_ id: UInt32, _ view: UIView) {
    active.removeValue(forKey: id)
    Self.resetEffects(on: view)
  }
}
