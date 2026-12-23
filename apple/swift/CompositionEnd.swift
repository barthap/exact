import UIKit

// The text outside the marked range survives conversion, even when the candidate changes length.
@MainActor private final class MarkedRange {
  static let key = unsafeBitCast(MarkedRange.self, to: UnsafeRawPointer.self)
  let generation: UInt32
  let prefix: Int
  let suffix: Int
  let secure: Bool
  var pending = false
  var observer: CFRunLoopObserver?

  init(_ input: TextInputView, _ range: UITextRange, _ generation: UInt32) {
    self.generation = generation
    prefix = input.offset(from: input.beginningOfDocument, to: range.start)
    suffix = input.offset(from: range.end, to: input.endOfDocument)
    secure = input.textInputIsSecure
  }

  deinit { observer.map(CFRunLoopObserverInvalidate) }
}

extension SessionView {
  func forgetMarkedRange(_ input: TextInputView) {
    objc_setAssociatedObject(input, MarkedRange.key, nil, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
  }

  func observeMarkedRange(_ input: TextInputView) {
    let id = UInt32(clamping: input.tag)
    let previous = objc_getAssociatedObject(input, MarkedRange.key) as? MarkedRange
    if let range = input.markedTextRange {
      guard previous == nil, views[id] === input, let scene = snapshot, let node = scene.node(id),
        let hints: ExactSceneFieldHints = scene.row(id, .fieldhints), hints.editor_events & 2 != 0
      else { return }
      let mark = MarkedRange(input, range, node.generation)
      objc_setAssociatedObject(input, MarkedRange.key, mark, .OBJC_ASSOCIATION_RETAIN_NONATOMIC)
      // Unmarking unchanged text can skip both the edit and selection delegates.
      mark.observer = CFRunLoopObserverCreateWithHandler(
        nil, CFRunLoopActivity.beforeWaiting.rawValue, true, 0
      ) { [weak self, weak input] observer, _ in
        guard let self, let input, self.views[id] === input else {
          return CFRunLoopObserverInvalidate(observer)
        }
        if input.markedTextRange == nil { self.textInputDidChangeSelection(input) }
      }
      CFRunLoopAddObserver(CFRunLoopGetMain(), mark.observer, .commonModes)
      return
    }
    guard let mark = previous, !mark.pending else { return }
    mark.pending = true
    // UIKit may announce selection before it installs the final candidate.
    DispatchQueue.main.async { [weak self, weak input, weak mark] in
      guard let self, let input, let mark else { return }
      mark.pending = false
      guard input.markedTextRange == nil else { return }
      self.forgetMarkedRange(input)
      guard self.views[id] === input, let scene = self.snapshot, let current = scene.node(id),
        mark.generation == current.generation, current.flags & SceneFlag.disabled == 0,
        !scene.fieldInert(id), let target = scene.nativeTarget(id)
      else { return }
      let value = input.textInputText
      let length = value.utf16.count - mark.prefix - mark.suffix
      let data =
        length > 0
        ? (value as NSString).substring(with: NSRange(location: mark.prefix, length: length)) : ""
      let secure = mark.secure || input.textInputIsSecure
      let request = UInt64(data.utf8.count) << 1 | (secure ? 1 : 0)
      self.nativeInput(target, .compositionend, request: request, value: data + value)
    }
  }
}
