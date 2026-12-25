@MainActor
func publishVisibility(_ screen: ScreenController, _ visible: Bool) {
  for view in screen.sessions {
    guard let session = view.session else { continue }
    guard exact_session_visibility(session, visible) else {
      view.refuse(view.sessionError())
      continue
    }
    view.take()
  }
}
