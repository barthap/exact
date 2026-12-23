import Darwin
import UIKit
import XCTest

final class Observe: XCTestCase {
  private var events = [[String: Any]]()

  override func tearDownWithError() throws {
    let data = try JSONSerialization.data(withJSONObject: events, options: .prettyPrinted)
    save("events", XCTAttachment(data: data, uniformTypeIdentifier: "public.json"))
  }

  private func save(_ name: String, _ file: XCTAttachment) {
    file.name = name
    file.lifetime = .keepAlways
    add(file)
  }

  private func mark(_ step: String, _ facts: [String: Any] = [:]) {
    events.append([
      "step": step, "at": Date().timeIntervalSince1970,
      "uptime": ProcessInfo.processInfo.systemUptime, "facts": facts,
    ])
  }

  private struct Touch: Decodable {
    let moving: Double
    let from, to: [Double]
  }

  private struct List: Decodable {
    let button, toggle: [Double]
    let points: [[Double]]
    let lifts: Int
    let touch: Touch?

    func fixed(_ xy: [Double]) -> CGPoint {
      func axis(_ i: Int) -> Double {
        let origin = points[0][i]
        return origin + xy[0] * (points[1][i] - origin) + xy[1] * (points[2][i] - origin)
      }
      return CGPoint(x: axis(0), y: axis(1))
    }
  }

  // Set up the runner on the cover screen before unfolding the device.
  @MainActor func testRunner() {
    XCUIDevice.shared.press(.home)
    let app = XCUIApplication(bundleIdentifier: "org.example.indicator")
    app.launch()
    let note = app.staticTexts["readout"]
    XCTAssertTrue(note.waitForExistence(timeout: 10))
    mark("folded", ["label": note.label])
  }

  @MainActor private func study(_ mode: String) throws {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "org.example.indicator")
    app.launchArguments = [mode]
    app.launch()
    defer { app.terminate() }

    @MainActor func wait(_ test: String, _ text: String) {
      let label = app.staticTexts.matching(NSPredicate(format: test, text)).firstMatch
      XCTAssertTrue(label.waitForExistence(timeout: 15), text)
    }
    @MainActor func width(_ size: Int) {
      wait("label BEGINSWITH %@", "\(mode) · \(size) pt · ")
    }
    width(867)
    let panel = CGSize(width: 669, height: 951)
    let display = try XCTUnwrap(Displays.showing(panel))
    let choices = XCUIScreen.screens.filter {
      $0.responds(to: NSSelectorFromString("displayID")) && $0.value(forKey: "displayID") as? Int == display
    }
    XCTAssertEqual(choices.count, 1)
    let screen = try XCTUnwrap(choices.first)
    mark("panel", ["id": display, "sizes": Displays.sizes])

    @MainActor func read(_ name: String? = nil) throws -> List {
      let value = try XCTUnwrap(app.staticTexts["readout"].value as? String)
      let data = Data(value.utf8)
      if let name {
        mark("read", ["case": name, "list": try JSONSerialization.jsonObject(with: data)])
        save(name, XCTAttachment(screenshot: screen.screenshot()))
        mark(name + "-end")
      }
      return try JSONDecoder().decode(List.self, from: data)
    }

    var speed = 217 / 0.58
    @MainActor func drag(_ x: Double, across: Bool = false) throws {
      let a = [x, 502], b: [Double] = across ? [473, 502] : [x, 285]
      let before = try read()
      let from = before.fixed(a), to = before.fixed(b)
      mark("press", ["from": a, "to": b, "speed": speed, "screen": [from.x, from.y, to.x, to.y]])
      let sent = Synthesizer.drag(from: from, to: to, press: 0, velocity: speed, hold: 0,
                                  display: display, bounds: panel)
      XCTAssertTrue(sent == .injected)
      wait("label ENDSWITH %@", " · \(before.lifts + 1)")
      mark("lift")
    }
    @MainActor func tap(_ xy: [Double]) throws {
      let before = try read(), p = before.fixed(xy)
      mark("tap", ["at": xy, "screen": [p.x, p.y]])
      XCTAssertTrue(Synthesizer.tap([p], display: display, bounds: panel) == .injected)
      wait("label ENDSWITH %@", " · \(before.lifts + 1)")
    }

    var trials = [(speed: Double, error: Double)]()
    for i in 1...4 {
      try drag(690)
      let touch = try XCTUnwrap(read("calibration-\(i)").touch)
      for (actual, asked) in zip(touch.from + touch.to, [690.0, 502, 690, 285]) {
        XCTAssertEqual(actual, asked, accuracy: 2)
      }
      XCTAssertGreaterThan(touch.moving, 0)
      trials.append((speed, abs(touch.moving - 0.58)))
      if abs(touch.moving - 0.58) < 1 / 60.0 { break }
      speed *= touch.moving / 0.58
    }
    speed = try XCTUnwrap(trials.min { $0.error < $1.error }).speed

    @MainActor func fresh(_ name: String) throws {
      app.launch()
      width(867)
      _ = try read(name)
    }
    @MainActor func pull(_ name: String, _ x: Double = 690) throws {
      try drag(x, across: name == "across-lifted")
      _ = try read(name)
    }

    try fresh("buttons")
    let b = try read().button
    for (name, fraction) in [("past-edge", 0.75), ("in-row", 0.25)] {
      try tap([b[0] + b[2] * fraction, b[1] + b[3] / 2])
      _ = try read(name)
    }
    for (name, x) in [("near", 872.0), ("middle", 905.0), ("far", 946.0), ("across", 690.0)] {
      try fresh(name)
      try pull(name + "-lifted", x)
      try pull(name + "-inside")
    }
    try fresh("first")
    try pull("rows")
    for name in ["off", "on"] {
      try tap(read().toggle)
      _ = try read(name)
      try pull(name + "-lifted")
    }

    // Ask the host to turn the device and wait for the app to lay out.
    let pipe = URL.documentsDirectory.appending(path: "turn")
    let fd = pipe.path.withCString { Darwin.open($0, O_WRONLY | O_NONBLOCK | O_NOFOLLOW) }
    XCTAssertGreaterThanOrEqual(fd, 0, pipe.path)
    defer { Darwin.close(fd) }
    for (name, request, size, x) in [("tall", "T", 669, 350.0), ("back", "B", 867, 690.0)] {
      mark("turn", ["request": request])
      XCTAssertEqual(request.withCString { Darwin.write(fd, $0, 1) }, 1)
      width(size)
      _ = try read(name)
      try pull(name + "-lifted", x)
    }
  }

  @MainActor func testList() throws { try study("list") }
  @MainActor func testInset() throws { try study("inset") }
  @MainActor func testOpen() throws { try study("open") }
  @MainActor func testContent() throws { try study("content") }
}
