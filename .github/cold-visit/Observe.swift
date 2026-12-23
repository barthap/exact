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

  private struct Drag {
    let start: [Double]
    let end: [Double]

    static func up(_ x: Double) -> Drag {
      Drag(start: [x, 502], end: [x, 285])
    }
  }

  @MainActor private func drag(_ app: XCUIApplication, _ path: Drag, _ speed: Double) {
    let zero = app.coordinate(withNormalizedOffset: .zero)
    @MainActor func point(_ xy: [Double]) -> XCUICoordinate {
      zero.withOffset(CGVector(dx: xy[0], dy: xy[1]))
    }
    mark("press", ["from": path.start, "to": path.end, "speed": speed])
    point(path.start).press(
      forDuration: 0, thenDragTo: point(path.end),
      withVelocity: XCUIGestureVelocity(CGFloat(speed)),
      thenHoldForDuration: 0)
    mark("lift")
  }

  private var wide = UIDeviceOrientation.portrait
  private var tall = UIDeviceOrientation.landscapeLeft

  @MainActor private func turnBothWays(_ app: XCUIApplication) throws {
    let poses: [UIDeviceOrientation] = [
      .landscapeLeft, .landscapeRight, .portrait, .portraitUpsideDown,
    ]
    let id = "\(UIInterfaceOrientation.landscapeLeft.rawValue)-951-669-right-84"
    // Measure which way to hold this panel in each interface orientation.
    @MainActor func turn(_ first: UIDeviceOrientation, to target: String) -> UIDeviceOrientation? {
      for pose in [first] + poses.filter({ $0 != first }) + [first] {
        let reading = app.staticTexts["\(target)-held-\(pose.rawValue)"]
        XCUIDevice.shared.orientation = pose
        let matched = reading.waitForExistence(timeout: 4)
        sample(app, "\(target)-\(pose.rawValue)")
        mark("turn", ["device": pose.rawValue, "target": target, "matched": matched])
        if matched && reading.exists {
          mark("gauge", ["reading": reading.label])
          return pose
        }
      }
      return nil
    }
    tall = try XCTUnwrap(turn(tall, to: "\(UIInterfaceOrientation.portrait.rawValue)-669-951"))
    wide = try XCTUnwrap(turn(wide, to: id))
  }

  @MainActor private func measured(
    _ path: Drag, _ speed: Double, on app: XCUIApplication
  ) throws -> Double? {
    let start = ProcessInfo.processInfo.systemUptime
    drag(app, path, speed)
    let report = try read(app)
    let sample = try XCTUnwrap(report["touch"] as? [String: Any])
    XCTAssertGreaterThan(try XCTUnwrap(sample["began"] as? Double), start)
    mark("calibration", report)
    func same(_ key: String, _ target: [Double]) -> Bool {
      guard let at = sample[key] as? [Double], at.count == 2 else { return false }
      return abs(at[0] - target[0]) < 2 && abs(at[1] - target[1]) < 2
    }
    if same("from", path.start), same("to", path.end),
      let duration = sample["moving"] as? Double, duration > 0
    {
      return duration
    }
    return nil
  }

  @MainActor private func matchSpeed(on app: XCUIApplication) throws -> Double {
    var speed = 217 / 0.58
    var closest = Double.infinity
    var best = speed
    for _ in 0..<4 {
      let time = try XCTUnwrap(measured(.up(690), speed, on: app))
      let miss = abs(time - 0.58)
      if miss < closest {
        best = speed
        closest = miss
      }
      if miss < 1 / 60.0 { break }
      speed *= time / 0.58
    }
    mark("nearest-speed", ["chosen": best, "error": closest])
    return best
  }

  @MainActor private func sample(_ app: XCUIApplication, _ name: String) {
    mark(name)
    save(name, XCTAttachment(screenshot: app.screenshot()))
    mark(name + "-end")
  }

  @MainActor private func read(_ app: XCUIApplication) throws -> [String: Any] {
    let note = app.staticTexts["readout"]
    XCTAssertTrue(note.waitForExistence(timeout: 10))
    let text = try XCTUnwrap(note.value as? String)
    let data = try JSONSerialization.jsonObject(with: Data(text.utf8))
    return try XCTUnwrap(data as? [String: Any])
  }

  @MainActor private func study(_ mode: String) throws {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "org.example.indicator")
    app.launchArguments = [mode]
    app.launch()
    defer { app.terminate() }
    try turnBothWays(app)
    let speed = try matchSpeed(on: app)

    @MainActor func capture(_ name: String) throws {
      let record = try read(app)
      XCTAssertEqual(record["mode"] as? String, mode)
      mark("read", ["case": name, "list": record])
      sample(app, name)
    }

    @MainActor func turn(_ name: String, sideways: Bool) throws {
      let target = sideways ? wide : tall
      XCUIDevice.shared.orientation = target
      let shape = sideways ? "\(UIInterfaceOrientation.landscapeLeft.rawValue)-951-669-right-84"
        : "\(UIInterfaceOrientation.portrait.rawValue)-669-951"
      XCTAssertTrue(app.staticTexts["\(shape)-held-\(target.rawValue)"].waitForExistence(timeout: 10))
      try capture(name)
    }

    @MainActor func fresh(_ name: String) throws {
      app.terminate()
      app.launch()
      try turn(name, sideways: true)
    }

    @MainActor func pull(_ name: String, _ gesture: Drag) throws {
      drag(app, gesture, speed)
      try capture(name)
    }

    try fresh("first")
    try pull("rows", .up(690))
    for name in ["off", "on"] {
      app.buttons["Toggle inset"].tap()
      try capture(name)
      try pull(name + "-lifted", .up(690))
    }
    try turn("tall", sideways: false)
    try pull("tall-lifted", .up(350))
    try turn("back", sideways: true)
    try pull("back-lifted", .up(690))

    try fresh("buttons")
    let frame = try XCTUnwrap(read(app)["button"] as? [Double])
    XCTAssertEqual(frame.count, 4)
    for (spot, fraction) in [("past-edge", 0.75), ("in-row", 0.25)] {
      let x = frame[0] + frame[2] * fraction
      let y = frame[1] + frame[3] / 2
      mark("tap", ["at": [x, y]])
      app.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: x, dy: y)).tap()
      try capture(spot)
    }
    let checks: [(String, Drag)] = [
      ("near", .up(872)), ("middle", .up(905)), ("far", .up(946)),
      ("across", Drag(start: [690, 502], end: [473, 502])),
    ]
    for (name, gesture) in checks {
      try fresh(name)
      try pull(name + "-lifted", gesture)
      try pull(name + "-inside", .up(690))
    }
  }

  @MainActor func testRunner() { XCUIDevice.shared.press(.home) }

  @MainActor func testList() throws { try study("list") }
  @MainActor func testInset() throws { try study("inset") }
  @MainActor func testOpen() throws { try study("open") }
  @MainActor func testContent() throws { try study("content") }
}
