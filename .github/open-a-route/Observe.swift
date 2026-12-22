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
  @MainActor func testPage100() throws { try visit("page-100") }
  @MainActor func testPage300() throws { try visit("page-300") }
  @MainActor func testPage600() throws { try visit("page-600") }
  @MainActor func testSheet0() throws { try visit("sheet-0") }
  @MainActor func testSheet100() throws { try visit("sheet-100") }
  @MainActor func testSheet300() throws { try visit("sheet-300") }

  @MainActor func testZPageEnd() throws { try visit("page-600", scroll: true) }
  @MainActor func testZSheetEnd() throws { try visit("sheet-300", scroll: true) }

  @MainActor private func visit(_ route: String, scroll: Bool = false) throws {
    continueAfterFailure = false
    let env = ProcessInfo.processInfo.environment
    let labels = try XCTUnwrap(env["PRESS_LINKS"]).components(separatedBy: " ")
    let mode = try XCTUnwrap(env["PRESS_MODE"])
    XCTAssertEqual(scroll, mode == "reach")
    let name = scroll ? route + "-end" : route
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
    XCTAssertTrue(app.wait(for: .notRunning, timeout: 10))
    let tag = try XCTUnwrap(labels.firstIndex(of: route))
    if scroll {
      XCTAssertNil(env["PRESS_RECORDER"])
      app.launchEnvironment = [:]
    } else {
      let recorder = try XCTUnwrap(env["PRESS_RECORDER"])
      app.launchEnvironment = [
        "DYLD_INSERT_LIBRARIES": recorder, "PRESS_RECORDER": recorder,
        "PRESS_MODE": mode, "PRESS_TAG": String(tag),
      ]
    }
    mark("launch", ["route": name, "mode": mode, "tag": tag])
    app.launch()
    XCTAssertTrue(app.wait(for: .runningForeground, timeout: 30))

    let title = "\(n) rows"
    let home = find((sheet ? "Open a sheet of " : "Push a page of ") + title)
    let heading = find(title)
    for press in 1...(scroll || mode == "calibration" ? 1 : 3) {
      let visit = "\(name)-\(press)"
      XCTAssertTrue(home.wait(for: \.isHittable, toEqual: true, timeout: 30), app.debugDescription)
      XCTAssertFalse(heading.exists)
      mark("ready", ["visit": visit, "link": rect(home), "window": rect(app)])
      if press == 1 { capture(visit + "-home") }
      let point = home.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
      let p = point.screenPoint
      mark("aim", ["x": p.x, "y": p.y])
      Thread.sleep(forTimeInterval: 2.5)
      mark("tap")
      point.tap()
      mark("returned")
      Thread.sleep(forTimeInterval: 1.8)

      mark("read")
      XCTAssertTrue(heading.waitForExistence(timeout: 10), app.debugDescription)
      XCTAssertTrue(app.frame.contains(heading.frame))
      if n > 0 {
        let first = find("Row 1")
        XCTAssertTrue(first.exists && app.frame.contains(first.frame), app.debugDescription)
      }
      mark("opened", ["label": heading.label, "title": rect(heading)])
      capture(visit + "-destination")

      if scroll {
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
          if count % 12 == 0 { capture(visit + "-swipes-\(count)") }
        }
        XCTAssertTrue(near.isHittable, "The swipes must get within four rows of the end.")
        XCTAssertFalse(start.isHittable)

        for stop in 0...3 {
          if stop > 0 { swipe() }
          Thread.sleep(forTimeInterval: 1.5)
          capture(visit + "-rest-\(stop)")
          let rows: [[String: Any]] = ((n - 4)...n).map { i in
            let row = find("Row \(i)")
            return [
              "row": i, "frame": row.exists ? rect(row) : [], "hit": row.isHittable,
            ]
          }
          mark("at-rest", ["rows": rows, "swipes": count, "stop": stop])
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
      XCTAssertTrue(heading.waitForNonExistence(timeout: 10))
      XCTAssertTrue(home.wait(for: \.isHittable, toEqual: true, timeout: 10))
      mark("home", ["label": home.label])
    }
    Thread.sleep(forTimeInterval: 2.5)
    capture(name + "-returned")
    app.terminate()
    XCTAssertTrue(app.wait(for: .notRunning, timeout: 10))
    mark("end", ["route": name])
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
