import UIKit

// UIKit can ask about the first replacement before it installs the mark.
// Keep only the extents outside the edit, never a copy of the field's text.
@MainActor
private final class FieldReplacement {
  static let key = unsafeBitCast(FieldReplacement.self, to: UnsafeRawPointer.self)
  let start: Int
  let tail: Int
  let removed: Int
  var correcting = false
  var observer: CFRunLoopObserver?

  init(_ start: Int, _ tail: Int, _ removed: Int) {
    self.start = start
    self.tail = tail
    self.removed = removed
  }

  deinit { observer.map(CFRunLoopObserverInvalidate) }
}

extension SessionView {
  private func limit(_ input: TextInputView) -> Int? {
    guard let row: ExactSceneFieldHints = snapshot?.row(UInt32(clamping: input.tag), .fieldhints),
      row.max_length_plus_one != 0
    else { return nil }
    return Int(row.max_length_plus_one) - 1
  }

  func textInputShouldChange(_ input: TextInputView, _ range: NSRange, _ text: String) -> Bool {
    guard textInputPermitsEdit(input, continuingComposition: true) else { return false }
    guard input.markedTextRange == nil, let limit = limit(input) else { return true }
    let current = objc_getAssociatedObject(input, FieldReplacement.key) as? FieldReplacement
    if current?.correcting == true { return true }
    let count = input.textInputText.utf16.count
    let change =
      count - range.length + text.utf16.count > limit && !text.isEmpty
      ? FieldReplacement(range.location, count - NSMaxRange(range), range.length) : nil
    objc_setAssociatedObject(
      input, FieldReplacement.key, change, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
    return true
  }

  func acceptFieldLength(_ input: TextInputView) -> Bool {
    let key = FieldReplacement.key
    let edit = objc_getAssociatedObject(input, key) as? FieldReplacement
    if edit?.correcting == true { return false }
    if let mark = input.markedTextRange {
      guard limit(input) != nil else { return true }
      let start = input.offset(from: input.beginningOfDocument, to: mark.start)
      let tail = input.offset(from: mark.end, to: input.endOfDocument)
      let change = FieldReplacement(start, tail, 0)
      // Removing a mark alone may produce neither a change nor a selection callback.
      let id = UInt32(clamping: input.tag)
      let generation = snapshot?.node(id)?.generation
      change.observer = CFRunLoopObserverCreateWithHandler(
        nil, CFRunLoopActivity.beforeWaiting.rawValue, true, 0
      ) { [weak self, weak input] observer, _ in
        guard let self, let input, self.views[id] === input,
          self.snapshot?.node(id)?.generation == generation
        else {
          CFRunLoopObserverInvalidate(observer)
          return
        }
        guard input.markedTextRange == nil else { return }
        CFRunLoopObserverInvalidate(observer)
        if let limit = self.limit(input), input.textInputText.utf16.count > limit {
          self.textInputDidEdit(input)
        } else {
          objc_setAssociatedObject(input, key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
        }
      }
      objc_setAssociatedObject(input, key, change, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
      CFRunLoopAddObserver(CFRunLoopGetMain(), change.observer, .commonModes)
      return true
    }
    guard let edit else { return true }
    defer { objc_setAssociatedObject(input, key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC) }
    guard let limit = limit(input) else { return true }
    let value = input.textInputText as NSString
    let end = value.length - edit.tail
    var cut = max(edit.start, limit - edit.tail)
    guard cut < end else { return true }
    if cut > edit.start && (0xDC00...0xDFFF).contains(value.character(at: cut)) { cut -= 1 }
    edit.correcting = true
    guard let range = input.textInputRange(NSRange(location: cut, length: end - cut)) else {
      return false
    }
    input.replace(range, withText: "")
    return edit.observer != nil || edit.removed > 0 || cut > edit.start
  }
}
