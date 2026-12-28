import type { LiveState, TriggerKey } from '#lib/types/index.js';

export type LiveKey = 'height' | TriggerKey;

/** What VRChat last reported about you, in words. */
export function liveText(key: LiveKey, { states, height, scaling }: LiveState): string {
  const known = (state: string, yes: string, no: string) =>
    `VRChat says: ${state in states ? (states[state] ? yes : no) : 'unknown'}.`;
  switch (key) {
    case 'height':
      if (!scaling) return "This world doesn't allow changing your size.";
      return height
        ? `You're at ${Math.round(height * 100) / 100} m.`
        : "VRChat hasn't said how tall you are yet.";
    case 'mute':
      return known('MuteSelf', 'muted', 'unmuted');
    case 'afk':
      return known('AFK', 'AFK', 'not AFK');
    case 'sit':
      return known('Seated', 'sitting', 'not sitting');
  }
}
