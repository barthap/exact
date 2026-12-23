// A separate executable in Contents/Helpers. Only the app parses MCP frames.
import Foundation

private func fail(_ message: String) -> Never {
  fputs("exact-mcp: \(message)\n", stderr)
  exit(1)
}

private func connectStore() -> Int32 {
  guard CommandLine.arguments.count == 1,
    let executable = Bundle.main.executableURL,
    let app = Bundle(
      url: executable.deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent()),
    let id = app.bundleIdentifier,
    let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)
      .first
  else { fail("Run the helper inside the app bundle with no arguments.") }

  let dir = base.appendingPathComponent(id).appendingPathComponent("mcp")
  var info = stat()
  guard lstat(dir.path, &info) == 0, info.st_uid == geteuid(),
    info.st_mode & S_IFMT == S_IFDIR, info.st_mode & 0o077 == 0
  else { fail("Open the app and enable local access in a private mcp directory.") }

  var address = sockaddr_un()
  address.sun_family = sa_family_t(AF_UNIX)
  let path = dir.appendingPathComponent("stdio").path.utf8CString
  withUnsafeMutableBytes(of: &address.sun_path) { bytes in
    guard path.count <= bytes.count else { fail("The app's socket path is too long.") }
    path.withUnsafeBytes { bytes.copyBytes(from: $0) }
  }
  let fd = socket(AF_UNIX, SOCK_STREAM, 0)
  var uid: uid_t = 0
  var gid: gid_t = 0
  let result = withUnsafePointer(to: &address) {
    $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
      connect(fd, $0, socklen_t(MemoryLayout<sockaddr_un>.size))
    }
  }
  guard result == 0, getpeereid(fd, &uid, &gid) == 0, uid == geteuid() else {
    fail("Open the app and enable local access for this account.")
  }
  var access = pollfd(fd: fd, events: Int16(POLLIN), revents: 0)
  var ready: UInt8 = 0
  guard poll(&access, 1, 30000) == 1, read(fd, &ready, 1) == 1, ready == 10 else {
    fail(
      "The app did not grant local access. Check for another connected client or a pending approval."
    )
  }
  return fd
}

private func copyStream(_ source: Int32, _ destination: Int32) {
  var buffer = [UInt8](repeating: 0, count: 16384)
  while true {
    let count = read(source, &buffer, buffer.count)
    if count == 0 { return }
    if count < 0 && errno == EINTR { continue }
    guard count > 0 else { fail("Could not read the local connection.") }
    buffer.withUnsafeBytes { bytes in
      var offset = 0
      while offset < count {
        let sent = write(destination, bytes.baseAddress! + offset, count - offset)
        if sent < 0 && errno == EINTR { continue }
        guard sent > 0 else { fail("Could not write to the local connection.") }
        offset += sent
      }
    }
  }
}

signal(SIGPIPE, SIG_IGN)
let peer = connectStore()
DispatchQueue.global().async {
  copyStream(STDIN_FILENO, peer)
  // The app may still owe replies when the client closes its input.
  shutdown(peer, SHUT_WR)
}
copyStream(peer, STDOUT_FILENO)
