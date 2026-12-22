import UIKit

extension SessionView {
  func textInputShouldChange(_ input: TextInputView, _ range: NSRange, _ text: String) -> Bool {
    guard textInputPermitsEdit(input, continuingComposition: true) else { return false }
    guard !text.isEmpty, input.markedTextRange == nil,
      let hints: ExactSceneFieldHints = snapshot?.row(UInt32(clamping: input.tag), .fieldhints),
      hints.max_length_plus_one != 0
    else { return true }
    let kept = input.textInputText.utf16.count - range.length
    let room = Int(hints.max_length_plus_one) - 1 - kept
    guard room > 0 else { return false }
    let replacement = text as NSString
    guard replacement.length > room else { return true }

    // Keep the text on both sides of a paste and never split a surrogate pair.
    let split = (0xDC00...0xDFFF).contains(replacement.character(at: room))
    let end = split ? room - 1 : room
    if end > 0, let target = input.textInputRange(range) {
      input.replace(target, withText: replacement.substring(to: end))
    }
    return false
  }
}
