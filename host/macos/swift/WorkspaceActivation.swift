extension MacDataTable {
  func installActivation() {
    table.target = self
    table.doubleAction = #selector(activateRow)
  }

  @objc private func activateRow() {
    let index = table.clickedRow
    guard !applying, rows.indices.contains(index) else { return }
    let row = rows[index]
    host?.activateWorkspaceRow(row.id, generation: row.generation)
  }
}

extension SessionView {
  func activateWorkspaceRow(_ id: UInt32, generation: UInt32) {
    guard let session, let snapshot, snapshot.acceptsWorkspaceRow(id, generation: generation)
    else { return }
    let target = ExactSceneTarget(
      revision: snapshot.header.revision, node: id, generation: generation)
    if postAppNativeEvent(session, target, SceneNativeEvent.doubletap.rawValue, "", snapshot) {
      take()
    }
  }
}
