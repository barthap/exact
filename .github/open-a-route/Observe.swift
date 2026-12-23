import UIKit
import XCTest

final class Observe: XCTestCase {
  private var events = [[String: Any]]()

  // XCTest can end a failed visit without running a Swift defer.
  override func tearDownWithError() throws {
    let data = try JSONSerialization.data(
      withJSONObject: events, options: [.prettyPrinted, .sortedKeys])
    keep("events", XCTAttachment(data: data, uniformTypeIdentifier: "public.json"))
    try super.tearDownWithError()
  }

  @MainActor func testRunner() {
    XCUIDevice.shared.press(.home)
    XCTAssertFalse(XCUIScreen.main.screenshot().pngRepresentation.isEmpty)
  }

  @MainActor func testPage0() throws { try visit("page-0") }
  @MainActor func testPage600() throws { try visit("page-600") }
  @MainActor func testSheet0() throws { try visit("sheet-0") }
  @MainActor func testSheet300() throws { try visit("sheet-300") }

  @MainActor private func visit(_ route: String) throws {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "org.example.presscost")

    func mark(_ step: String, _ facts: [String: Any] = [:]) {
      events.append([
        "step": step, "at": Date().timeIntervalSince1970,
        "uptime": ProcessInfo.processInfo.systemUptime, "facts": facts,
      ])
    }
    func find(_ label: String) -> XCUIElement {
      app.descendants(matching: .any).matching(NSPredicate(format: "label == %@", label))
        .firstMatch
    }
    func capture(_ name: String) {
      mark(name + "-start")
      keep(name, XCTAttachment(screenshot: XCUIScreen.main.screenshot()))
      mark(name + "-end")
    }

    XCUIDevice.shared.orientation = .portrait
    let sheet = route.hasPrefix("sheet-")
    let n = try XCTUnwrap(Int(route.components(separatedBy: "-").last ?? ""))
    app.terminate()
    XCTAssertEqual(app.state, .notRunning)
    app.launchEnvironment = [:]
    mark("launch", ["route": route])
    app.launch()

    func waitUntil(_ message: String, _ ready: () -> Bool) {
      let end = ProcessInfo.processInfo.systemUptime + 30
      while !ready() {
        guard ProcessInfo.processInfo.systemUptime < end else {
          XCTFail(message + "\n" + app.debugDescription)
          return
        }
        _ = RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.02))
      }
    }

    let title = "\(n) rows"
    let home = find((sheet ? "Open a sheet of " : "Push a page of ") + title)
    let heading = find(title)
    waitUntil("Cannot reach the link") { app.state == .runningForeground && home.isHittable }
    XCTAssertFalse(heading.exists)
    mark("ready", ["link": rect(home), "window": rect(app)])
    let point = home.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
    let p = point.screenPoint
    mark("aim", ["x": p.x, "y": p.y])
    mark("tap")
    point.tap()
    mark("returned")
    waitUntil("The tap did not open " + title) {
      heading.exists && !heading.frame.isEmpty && app.frame.contains(heading.frame)
    }
    if n > 0 {
      let first = find("Row 1")
      waitUntil("Cannot read row 1") {
        first.isHittable && app.frame.contains(first.frame)
      }
    }
    mark("opened", ["label": heading.label, "title": rect(heading)])
    capture(route + "-destination")

    if n > 0 {
      let window = app.frame
      let start = find("Row 1")
      let near = find("Row \(n - 4)")
      XCTAssertTrue(start.isHittable)
      XCTAssertFalse(near.isHittable)
      var visible: [XCUIElement] = []
      for i in 2...40 {
        let row = find("Row \(i)")
        guard row.isHittable && window.contains(row.frame) else { break }
        visible.append(row)
      }
      let upper = try XCTUnwrap(visible.first)
      let lower = try XCTUnwrap(visible.dropLast().last)
      let x = upper.frame.midX
      XCTAssertTrue(lower.frame.contains(CGPoint(x: x, y: lower.frame.midY)))
      XCTAssertGreaterThan(lower.frame.midY, upper.frame.maxY)

      // Keep both ends of each swipe inside the list, including in a short sheet.
      let origin = app.coordinate(withNormalizedOffset: CGVector(dx: 0, dy: 0))
      func point(_ y: CGFloat) -> XCUICoordinate {
        origin.withOffset(CGVector(dx: x - window.minX, dy: y - window.minY))
      }
      let from = point(lower.frame.midY)
      let to = point(upper.frame.midY)
      mark("swipe-path", [
        "first": rect(start), "from": rect(lower), "to": rect(upper), "x": x,
        "lower": lower.label, "upper": upper.label,
      ])
      var count = 0
      func swipe() {
        from.press(
          forDuration: 0, thenDragTo: to, withVelocity: .fast, thenHoldForDuration: 0)
        count += 1
      }

      while !near.isHittable && count < 120 {
        for _ in 0..<3 { swipe() }
        mark("scrolled", ["swipes": count])
        if count % 12 == 0 { capture(route + "-swipes-\(count)") }
      }
      XCTAssertTrue(near.isHittable, "The swipes must get within four rows of the end.")
      XCTAssertFalse(start.isHittable)

      let tail = ((n - 4)...n).map { find("Row \($0)") }
      func frames() -> [[Double]] { tail.map { $0.exists ? rect($0) : [] } }

      for stop in 0...3 {
        if stop > 0 { swipe() }
        waitUntil("The last rows kept moving") {
          let before = frames()
          let image = XCUIScreen.main.screenshot()
          let hits = tail.map { $0.isHittable }
          guard frames() == before else {
            mark("moving", ["stop": stop])
            return false
          }
          keep(route + "-rest-\(stop)", XCTAttachment(screenshot: image))
          mark("at-rest", ["stop": stop, "swipes": count, "frames": before, "hits": hits])
          return true
        }
      }
      XCTAssertFalse(start.isHittable)
    }

    if sheet {
      let close = find("Close")
      XCTAssertTrue(close.isHittable)
      mark("dismiss", ["button": rect(close)])
      close.tap()
    } else {
      let back = app.navigationBars.buttons.firstMatch
      XCTAssertTrue(back.isHittable)
      mark("back", ["button": rect(back), "label": back.label])
      back.tap()
    }
    waitUntil("Cannot return to the list of links") { !heading.exists && home.isHittable }
    mark("home", ["label": home.label])
    capture(route + "-returned")
    app.terminate()
    waitUntil("The app did not quit") { app.state == .notRunning }
    mark("end", ["route": route])
  }

  private func keep(_ name: String, _ file: XCTAttachment) {
    file.name = name
    file.lifetime = .keepAlways
    add(file)
  }

  @MainActor private func rect(_ element: XCUIElement) -> [Double] {
    let f = element.frame
    return [f.minX, f.minY, f.width, f.height]
  }
}
