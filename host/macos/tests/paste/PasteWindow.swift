extension NSPasteboard {
  static let fixture = NSPasteboard.withUniqueName()
  @objc class var fixtureBoard: NSPasteboard { fixture }
}

extension ExactMacAppDelegate {
  @MainActor func exerciseWindow() {
    // AppKit and the host both read the general board. Give this process its own.
    let general = class_getClassMethod(NSPasteboard.self, #selector(getter: NSPasteboard.general))!
    let own = class_getClassMethod(NSPasteboard.self, #selector(getter: NSPasteboard.fixtureBoard))!
    method_setImplementation(general, method_getImplementation(own))
    let board = NSPasteboard.general
    guard board.name == NSPasteboard.fixture.name else { fatalError("shared clipboard in use") }
    defer { board.releaseGlobally() }

    applicationDidFinishLaunching(Notification(name: NSApplication.didFinishLaunchingNotification))
    guard let window, let host = sessionView else { fatalError("missing window") }
    func find(_ name: String) -> UInt32? { host.testIds.first { $0.value == name }?.key }
    func text(_ name: String) -> String { find(name).flatMap { host.snapshot?.text($0) } ?? "" }
    func settle(_ label: String, _ ready: () -> Bool) {
      let deadline = Date().addingTimeInterval(10)
      while !ready() {
        if Date() > deadline { fatalError("\(label), log \(text("log"))") }
        RunLoop.main.run(until: Date().addingTimeInterval(0.01))
      }
    }
    settle("missing editors") { find("other") != nil }
    guard let area = (host.views[find("note")!] as? SceneTextAreaScroll)?.textArea,
      let line = host.views[find("line")!] as? SceneTextField,
      let other = host.views[find("other")!] as? SceneTextField
    else { fatalError("missing editors") }
    window.makeKeyAndOrderFront(nil)

    let picture = NSBitmapImageRep(
      bitmapDataPlanes: nil, pixelsWide: 7, pixelsHigh: 5, bitsPerSample: 8, samplesPerPixel: 4,
      hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    let folder = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try! FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: folder) }
    let report = folder.appendingPathComponent("été 50%.txt")
    let chart = folder.appendingPathComponent("chart.png")
    try! Data("report".utf8).write(to: report)
    try! picture.representation(using: .png, properties: [:])!.write(to: chart)

    var log = ""
    var seen: Set<String> = []
    func perform(_ editor: NSTextView, _ action: Selector) {
      let item = NSMenuItem(title: "Paste", action: action, keyEquivalent: "")
      guard window.firstResponder === editor, editor.validateUserInterfaceItem(item) else {
        fatalError("Paste is disabled for \(board.types ?? [])")
      }
      precondition(NSApp.sendAction(action, to: editor, from: item))
    }
    /// Pastes the board and returns the files that reached the handler.
    func paste(
      _ editor: NSTextView, _ carried: String, files: Int,
      with action: Selector = #selector(NSText.paste(_:))
    ) -> [URL] {
      perform(editor, action)
      log += "[\(carried)|\(files)]"
      settle("expected \(log)") { text("log") == log }
      let shown = Set(host.testIds.values.filter { $0.hasPrefix("file ") }.map { $0.dropFirst(5) })
      let added = shown.map(String.init).filter { seen.insert($0).inserted }.sorted()
      let root = FileManager.default.temporaryDirectory
        .appendingPathComponent(Bundle.main.bundleIdentifier!)
      return added.map { path in
        guard path.hasPrefix("app:/tmp/picked/") else { fatalError("path \(path)") }
        return root.appendingPathComponent(String(path.dropFirst("app:/tmp/".count)))
      }
    }
    func put(_ write: () -> Void) {
      board.clearContents()
      write()
    }

    for (label, target) in [("note", area as NSView), ("line", line)] {
      guard window.makeFirstResponder(target), let editor = window.firstResponder as? NSTextView
      else { fatalError("focus \(label)") }
      var typed = ""

      put { board.setData(picture.tiffRepresentation!, forType: .tiff) }
      let shot = paste(editor, "", files: 1)
      guard shot.count == 1, shot[0].lastPathComponent == "image.png",
        let copy = NSBitmapImageRep(data: try! Data(contentsOf: shot[0])),
        copy.pixelsWide == 7, copy.pixelsHigh == 5,
        try! Data(contentsOf: shot[0]).starts(with: [0x89, 0x50, 0x4e, 0x47])
      else { fatalError("\(label) screenshot \(shot)") }

      put {
        board.writeObjects([report as NSURL, chart as NSURL])
        board.setString("chart.png", forType: .string)
      }
      let carried = board.string(forType: .string)!
      let files = paste(editor, carried, files: 2)
      guard files.map(\.lastPathComponent) == ["été 50_.txt", "chart.png"],
        try! Data(contentsOf: files[0]) == Data("report".utf8)
      else { fatalError("\(label) files \(files)") }

      put {
        board.writeObjects([NSURL(string: "https://example.test/cat.png")!])
        board.setString("https://example.test/cat.png", forType: .string)
        board.setData(try! Data(contentsOf: chart), forType: .png)
      }
      guard paste(editor, "https://example.test/cat.png", files: 1).count == 1 else {
        fatalError("\(label) browser image")
      }
      guard editor.string == typed, text("\(label)State") == typed else {
        fatalError("\(label) typed \(editor.string) for a file")
      }

      put { board.setString("plain", forType: .string) }
      _ = paste(editor, "plain", files: 0)
      typed += "plain"
      settle("\(label) text") { editor.string == typed && text("\(label)State") == typed }

      // A spreadsheet adds a picture of the cells it copied.
      put {
        board.setString(" cells", forType: .string)
        board.setData(picture.tiffRepresentation!, forType: .tiff)
      }
      _ = paste(editor, " cells", files: 0, with: #selector(NSTextView.pasteAsPlainText(_:)))
      typed += " cells"
      settle("\(label) cells") { editor.string == typed && text("\(label)State") == typed }

      precondition(editor.tryToPerform(Selector(("undo:")), with: nil))
      settle("\(label) undo") { editor.string != typed }
      if label == "note" {
        settle("undo state") { text("noteState") == editor.string }
      }
    }

    // A field without a handler keeps the shared editor and AppKit's paste.
    let listener = window.firstResponder as! NSTextView
    precondition(window.makeFirstResponder(other))
    guard let shared = window.firstResponder as? NSTextView, shared !== listener,
      shared === window.fieldEditor(true, for: nil),
      (shared.textLayoutManager == nil) == (listener.textLayoutManager == nil)
    else { fatalError("the fields share an editor or lay text out differently") }
    put { board.setData(picture.tiffRepresentation!, forType: .tiff) }
    let item = NSMenuItem(title: "", action: #selector(NSText.paste(_:)), keyEquivalent: "")
    guard !shared.validateUserInterfaceItem(item) else { fatalError("Paste offers a picture") }
    guard text("log") == log else { fatalError("the other field reported a paste") }
  }
}
