import type { Control, EditorData, Parameter } from '#lib/types/index.js';

export const newControl = (): Control => ({
  param: '',
  name: '',
  also: [],
  menu: 'Added',
  use: true,
  custom: true,
});

/** What to say to change it. */
export function example(control: Control, wake: string): string {
  if (control.use === false) return 'Voice is off for this one.';
  const name = (control.name || 'name').toLowerCase();
  const value =
    control.type === 'Float' ? 'fifty percent' : control.type === 'Int' ? 'three' : 'on';
  return `“${wake}, ${name} ${value}”`;
}

/**
 * The text of "Other words". What you typed stays as it is while it means the same words, since
 * writing it out again would move the caret and add a space after the comma you just typed.
 */
export function wordsText(typed: string, also: string[]): string {
  const words = typed.split(',');
  const same = words.length === also.length && words.every((word, i) => word === also[i]);
  return same ? typed : also.join(', ');
}

const UNCHOSEN = 'Choose what it controls…';

/** What a control changes. With `typed` it also says of what type that is. */
export function targetText(params: Parameter[], param: string, typed: boolean): string {
  const target = params.find((p) => p.param === param);
  if (!target) return UNCHOSEN;
  return typed ? `${target.label}  ·  ${target.type}` : target.label || UNCHOSEN;
}

/** Points a control you added at something else. False when it already was. */
export function pointAt(control: Control, target: Parameter, params: Parameter[]): boolean {
  if (target.param === control.param) return false;
  // Extras of another type couldn't take the same value, so they go.
  const types = new Map(params.map((p) => [p.param, p.type]));
  control.extra = (control.extra ?? []).filter(
    (extra) =>
      extra !== target.param && (target.type === control.type || types.get(extra) === target.type)
  );
  control.param = target.param;
  control.address = target.address;
  control.type = target.type;
  delete control.source;
  return true;
}

export interface Extra {
  /** As saved, which can have another tag than it has on this avatar. */
  saved: string;
  text: string;
  /** Undefined when this avatar doesn't have it. */
  parameter: Parameter | undefined;
}

/** The other things that change along with a control. */
export function extrasOf(current: EditorData, control: Control): Extra[] {
  return [...new Set(control.extra)].map((saved) => {
    const param = control.more?.find((m) => m.saved === saved)?.param ?? saved;
    const parameter = current.params.find((p) => p.param === param);
    // You know your other toggles by the names you gave them.
    const toggle = current.controls.find(
      (c) => c !== control && c.param === param && c.name && !c.removed
    );
    return {
      saved,
      text: toggle?.name || parameter?.label || (saved.split('/').at(-1) ?? saved),
      parameter,
    };
  });
}

/** What to ask before removing it, or "" when it can simply be restored. */
export function removeQuestion({ name, param, custom, shared }: Control): string {
  if (shared) {
    const question = custom
      ? `Delete "${name}" from all avatars?`
      : `"${name}" is set for all avatars. Remove it from all of them?`;
    return `${question} It happens when you press Save.`;
  }
  return custom && (name || param)
    ? `Delete "${name || 'this control'}"? Controls you added can't be restored.`
    : '';
}
