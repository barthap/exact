@MainActor
func fontFamilyWeight(_ view: SessionView, _ id: UInt32, _ row: ExactSceneTextStyle) -> UInt32 {
  guard row.weight == 0, row.own_weight != 0 else { return row.weight }
  let heading: ExactSceneHeading? = view.snapshot?.row(id, .heading)
  return heading?.weight ?? 0
}
