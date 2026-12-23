import XCTest

final class MutationClock: XCTestCase {
  func testMutationContinuation() {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "org.exact.skeleton.mutation-clock.development")
    app.launchArguments = ["--transport-origin", mutationOrigin]
    app.launch()
    XCTAssertTrue(app.staticTexts["No reply"].waitForExistence(timeout: 5))
    app.buttons["Send mutation"].tap()
    XCTAssertTrue(
      app.staticTexts["Reply settled"].waitForExistence(timeout: 8), "mutation reply did not settle"
    )
    XCTAssertTrue(
      app.staticTexts["Continued"].waitForExistence(timeout: 2),
      "timer-free mutation continuation did not fire after its reply")
  }
}

final class IdleClock: XCTestCase {
  func testDevelopmentTimeAdvances() {
    assertTimeAdvances("development")
  }

  func testReleaseTimeAdvances() {
    assertTimeAdvances("release")
  }

  private func assertTimeAdvances(_ flavor: String) {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "org.exact.skeleton.idle-clock.\(flavor)")
    app.launch()
    XCTAssertTrue(app.staticTexts["Idle clock"].waitForExistence(timeout: 6))
    let time = app.staticTexts.matching(NSPredicate(format: "label CONTAINS ':'")).firstMatch
    XCTAssertTrue(time.waitForExistence(timeout: 3))
    let initial = time.label
    XCTAssertTrue(initial.contains(":"), "expected a formatted elapsed time, found \(initial)")
    let changed = XCTNSPredicateExpectation(
      predicate: NSPredicate(format: "label != %@", initial), object: time)
    XCTAssertEqual(
      XCTWaiter.wait(for: [changed], timeout: 4), .completed,
      "the idle timer-free \(flavor) product stayed at \(initial)")
    let settled = time.label
    XCTAssertTrue(settled.contains(":"), "expected a formatted elapsed time, found \(settled)")
    print("Idle clock \(flavor): \(initial) -> \(settled)")
  }
}

final class FrameHealth: XCTestCase {
  func testHiddenUpdates() throws {
    continueAfterFailure = false
    let app = XCUIApplication(bundleIdentifier: "org.exact.frame-health")
    app.launch()
    XCTAssertTrue(app.windows.firstMatch.waitForExistence(timeout: 6))
    let report = app.alerts["Frame Health"]
    XCTAssertFalse(report.exists)
    for action in ["Clear", "Copy Report"] {
      let content = try XCTUnwrap(app.windows.firstMatch.otherElements.allElementsBoundByIndex.last)
      content.tap(withNumberOfTaps: 1, numberOfTouches: 4)
      XCTAssertTrue(report.waitForExistence(timeout: 5))
      let result = report.staticTexts.matching(
        NSPredicate(format: "label CONTAINS 'UI updates'")
      ).firstMatch.label
      print("Hidden capture: \(result)")
      XCTAssertTrue(result.contains("late"))
      XCTAssertTrue(result.contains("Counting time"))
      XCTAssertFalse(result.contains("of 0 UI updates"))
      report.buttons[action].tap()
      XCTAssertTrue(report.waitForNonExistence(timeout: 5))
    }
  }
}
