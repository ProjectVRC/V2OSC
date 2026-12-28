/** VRChat's chatbox shows no more lines than this. */
const MAX_LINES = 9;

type TextBox = Pick<HTMLTextAreaElement, 'value' | 'selectionStart' | 'setSelectionRange'>;

/**
 * True when what's in the box fits. Otherwise the change is refused, rather than losing what was at
 * the end: `before` is put back, with the caret where it was.
 */
export function keepToLimit(box: TextBox, before: string): boolean {
  if (box.value.split('\n').length <= MAX_LINES) return true;
  const caret = Math.max(0, box.selectionStart - (box.value.length - before.length));
  box.value = before;
  box.setSelectionRange(caret, caret);
  return false;
}
