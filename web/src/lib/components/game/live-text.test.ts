import { expect, test } from 'vitest';
import { liveText } from './live-text.js';

const live = (states: Record<string, boolean>, height: number | null = null, scaling = true) => ({
  states,
  height,
  scaling,
});

test.each([
  ['mute', 'MuteSelf', 'muted', 'unmuted'],
  ['afk', 'AFK', 'AFK', 'not AFK'],
  ['sit', 'Seated', 'sitting', 'not sitting'],
] as const)('%s says what VRChat reported, or that it is unknown', (key, state, yes, no) => {
  expect(liveText(key, live({ [state]: true }))).toBe(`VRChat says: ${yes}.`);
  expect(liveText(key, live({ [state]: false }))).toBe(`VRChat says: ${no}.`);
  expect(liveText(key, live({}))).toBe('VRChat says: unknown.');
});

test('your height is rounded to centimeters', () => {
  expect(liveText('height', live({}, 1.6549))).toBe("You're at 1.65 m.");
  expect(liveText('height', live({}))).toBe("VRChat hasn't said how tall you are yet.");
  expect(liveText('height', live({}, 1.65, false))).toBe(
    "This world doesn't allow changing your size."
  );
});
