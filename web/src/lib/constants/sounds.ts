import type { SoundName } from '#lib/types/index.js';

/** The sounds the Audio page can switch on, each with its own `sound_<key>` setting. */
export const SOUNDS: { key: SoundName; name: string; note: string }[] = [
  {
    key: 'heard',
    name: 'Wake word heard',
    note: "When you say just the wake word and it's now listening. Only with “Stay awake”.",
  },
  {
    key: 'asleep',
    name: 'Stopped listening',
    note: 'The wait ran out, or you said “stop listening”. Only with “Stay awake”.',
  },
  { key: 'done', name: 'Command done', note: 'The command was carried out.' },
  {
    key: 'failed',
    name: 'Command not done',
    note: "It heard your wake word but couldn't do what followed.",
  },
  {
    key: 'error',
    name: "Something's wrong",
    note: "The microphone is lost, or VRChat can't be found.",
  },
];
