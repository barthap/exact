import UIKit
import XCTest

final class Observe: XCTestCase {
  private var events = [[String: Any]]()

  private func keep(_ name: String, _ file: XCTAttachment) {
    file.name = name
    file.lifetime = .keepAlways
    add(file)
  }

  override func tearDownWithError() throws {
    let json = try JSONSerialization.data(withJSONObject: events, options: .sortedKeys)
    keep("visit", XCTAttachment(data: json, uniformTypeIdentifier: "public.json"))
    try super.tearDownWithError()
  }

  @MainActor func testRunner() { XCUIDevice.shared.press(.home) }

  @MainActor func testSwipe() throws {
    continueAfterFailure = false
    let env = ProcessInfo.processInfo.environment
    let appName = try XCTUnwrap(env["CALENDAR_APP"])
    let stops = try XCTUnwrap(env["STOPS"]).split(separator: " ").map {
      try XCTUnwrap(Int($0))
    }
    let speed = try XCTUnwrap(Double(try XCTUnwrap(env["SPEED"])))
    let app = XCUIApplication(bundleIdentifier: "com.example." + appName)
    app.launch()
    defer { app.terminate() }
    let screen = app.frame
    events.append(["app": appName, "stops": stops, "screen": NSStringFromCGRect(screen),
      "scale": UIScreen.main.scale, "maxFPS": UIScreen.main.maximumFramesPerSecond])
    XCTAssertEqual(screen.size, CGSize(width: 669, height: 951))

    @MainActor func label(_ name: String) -> XCUIElement {
      app.descendants(matching: .any).matching(NSPredicate(format: "label == %@", name)).firstMatch
    }
    @MainActor func check(_ day: Int, _ index: Int, photo: Bool) -> (CGRect, CGRect) {
      if photo { keep("stop-\(index)", XCTAttachment(screenshot: app.screenshot())) }
      let header = label("Page \(appName == "still" ? 0 : day)")
      let body = label(appName == "reported" ? "Page \(day) row 0" : "Overview for day \(day)")
      if !header.waitForExistence(timeout: 10) || !body.waitForExistence(timeout: 10) {
        keep("missing-\(index)", XCTAttachment(string: app.debugDescription))
        keep("screen-\(index)", XCTAttachment(screenshot: app.screenshot()))
        XCTFail("Could not read day \(day)")
      }
      let top = header.frame
      let row = body.frame
      events.append([
        "index": index, "at": ProcessInfo.processInfo.systemUptime, "day": day,
        "header": header.label, "top": NSStringFromCGRect(top),
        "text": body.label, "frame": NSStringFromCGRect(row), "hittable": body.isHittable,
      ])
      XCTAssertTrue(body.isHittable)
      return (top, row)
    }

    let (header, first) = check(0, 0, photo: true)
    let origin = app.coordinate(withNormalizedOffset: .zero)
    @MainActor func tip(_ offset: CGFloat) -> XCUICoordinate {
      let p = CGPoint(x: header.minX + offset, y: first.midY)
      XCTAssertTrue(screen.contains(p))
      return origin.withOffset(CGVector(dx: p.x - screen.minX, dy: p.y - screen.minY))
    }
    let left = tip(44)
    let right = tip(316)
    events.append(["left": NSStringFromCGPoint(left.screenPoint), "right": NSStringFromCGPoint(right.screenPoint)])
    var seen = [0: first]
    var here = 0
    for (i, day) in stops.enumerated() {
      XCTAssertTrue((0...90).contains(day) && abs(here - day) == 1)
      let (from, to) = day > here ? (right, left) : (left, right)
      let wall = Date().timeIntervalSince1970
      let start = ProcessInfo.processInfo.systemUptime
      from.press(
        forDuration: 0, thenDragTo: to, withVelocity: XCUIGestureVelocity(CGFloat(speed)),
        thenHoldForDuration: 0)
      events.append([
        "swipe": i + 1, "from": here, "to": day, "speed": speed,
        "wall": wall, "start": start, "returned": ProcessInfo.processInfo.systemUptime,
      ])
      // Let deceleration and the 300 ms data update finish before asking XCTest for a snapshot.
      Thread.sleep(forTimeInterval: 1.25)
      if day < 2 || day >= 45 || day.isMultiple(of: 10) || i + 1 == stops.count {
        let (_, row) = check(day, i + 1, photo: i == 0 || i + 1 == stops.count)
        if let prior = seen[day] { XCTAssertEqual(row.minX, prior.minX, accuracy: 1) }
        seen[day] = row
      }
      here = day
    }
  }
}
