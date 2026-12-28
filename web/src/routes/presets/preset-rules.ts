import type { Control, OscValue, Preset, PresetStep } from '#lib/types/index.js';

/** The controls a preset can set. */
export const usableControls = (controls: Control[]) =>
  controls.filter((c) => !c.removed && c.param && c.name);

export const displayName = (preset: Preset) => preset.name.trim() || '(unnamed)';

export const stepFor = (preset: Preset, control: Control) =>
  preset.steps.find((s) => s.param === control.param);

const makeStep = (control: Control, value: boolean | number): PresetStep => ({
  param: control.param,
  value,
  ...(control.type === 'Int' ? { int: true } : {}),
});

/** Null leaves the control alone. */
export function setStep(preset: Preset, control: Control, value: boolean | number | null) {
  preset.steps = preset.steps.filter((s) => s.param !== control.param);
  if (value !== null) preset.steps.push(makeStep(control, value));
}

export const countSteps = (preset: Preset, controls: Control[]) =>
  controls.filter((c) => stepFor(preset, c)).length;

/** The highest number you can type: sliders are shown in percent. */
export const highest = (control: Control) => (control.type === 'Float' ? 100 : 255);
const scale = (control: Control) => (control.type === 'Float' ? 100 : 1);

/** What a number box shows for a step. Blank leaves the control alone. */
export function boxText(preset: Preset, control: Control) {
  const step = stepFor(preset, control);
  return step ? String(Math.round(Number(step.value) * scale(control))) : '';
}

/** The value for what was typed in a number box, kept within its limits. */
export const boxValue = (control: Control, text: string) =>
  text === '' ? null : Math.min(highest(control), Math.max(0, Number(text))) / scale(control);

/** The steps for things this avatar doesn't have, which only a preset for every avatar uses. */
export const elsewhereSteps = (preset: Preset) => (preset.global && preset.elsewhere) || [];

/** A plain sentence of what the preset does. */
export function describe(preset: Preset, controls: Control[]) {
  const on: string[] = [];
  const off: string[] = [];
  const amounts: string[] = [];
  for (const control of controls) {
    const step = stepFor(preset, control);
    if (!step) continue;
    const { name, type } = control;
    if (type === 'Bool') (step.value ? on : off).push(name);
    else if (type === 'Float') amounts.push(`${name} ${Math.round(Number(step.value) * 100)}%`);
    else amounts.push(`${name} ${Number(step.value)}`);
  }
  const parts = [
    on.length && `Turns on: ${on.join(', ')}`,
    off.length && `Turns off: ${off.join(', ')}`,
    amounts.length && `Sets: ${amounts.join(', ')}`,
  ].filter(Boolean);
  if (parts.length) return parts.join('  ·  ');
  return elsewhereSteps(preset).length ? 'Nothing on this avatar.' : 'Nothing chosen yet.';
}

export function describeElsewhere({ name, param, value, int }: PresetStep) {
  const amount =
    typeof value === 'boolean'
      ? value
        ? 'on'
        : 'off'
      : int
        ? value
        : `${Math.round(value * 100)}%`;
  return `${name || param.split('/').pop()} ${amount}`;
}

/**
 * A copy to put under the original. It needs its own phrase to be sayable, so it gets "... copy" and
 * leaves the other phrases behind.
 */
export function copyPreset(preset: Preset, all: Preset[]): Preset {
  const taken = new Set(all.map((p) => p.name.trim().toLowerCase()));
  const base = preset.name.trim();
  let name = base && `${base} copy`;
  for (let n = 2; name && taken.has(name.toLowerCase()); n++) name = `${base} copy ${n}`;
  return {
    name,
    also: [],
    steps: preset.steps.map((step) => ({ ...step })),
    global: preset.global,
    shown: { ...preset.shown },
    elsewhere: (preset.elsewhere ?? []).map((step) => ({ ...step })),
  };
}

/** A preset of everything as you're wearing it. Controls VRChat hasn't reported are left alone. */
export function presetFromValues(controls: Control[], values: Record<string, OscValue>): Preset {
  const steps = controls
    .filter((c) => c.param in values)
    .map((c) => makeStep(c, c.type === 'Bool' ? !!values[c.param] : Number(values[c.param])));
  return { name: '', also: [], steps };
}

/** Which other parameters change along with each control, as they are on the page. */
export const extrasByParam = (controls: Control[]): Record<string, string[]> =>
  Object.fromEntries(controls.map((c) => [c.param, c.extra ?? []]));
