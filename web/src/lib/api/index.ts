import type { Backend, OscValue, Snapshot } from '#lib/types/index.js';
import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

/** Every call the pages can make, with the names its command in src/commands.rs gives them. */
const ARGUMENTS = {
  providers: [],
  adoptAliases: ['aliases'],
  state: [],
  setSetting: ['key', 'value'],
  listenAnyway: [],
  clearLog: [],
  submit: ['text'],
  record: [],
  undo: [],
  avatars: [],
  picture: ['id'],
  wear: ['id'],
  setVoiceName: ['id', 'text'],
  editor: ['id'],
  defaults: ['id', 'controls'],
  save: ['id', 'controls', 'presets', 'actions'],
  renameMenu: ['id', 'menu', 'name'],
  watchReadings: ['id'],
  currentValues: ['id'],
  press: ['id', 'param', 'value'],
  tryParam: ['id', 'param', 'extra'],
  applyPreset: ['id', 'name', 'steps', 'extras'],
  pickStart: ['id', 'known'],
  pickStop: [],
  gamePage: [],
  gamePress: ['phrase'],
  setZoom: ['value'],
  saveHeight: ['value'],
  setGroup: ['key', 'on'],
  setAnnounce: ['on', 'nickname', 'hide'],
  sendChat: ['text'],
  saveChat: ['rows', 'sound'],
  setAuto: ['key', 'start', 'end', 'restore'],
  microphones: [],
  speakers: [],
  playSound: ['name'],
  vrcxStatus: [],
  chooseVrcx: ['forget'],
  vrcxdNote: [],
  vrcxdRefresh: [],
  choosePython: [],
  importPython: [],
  exportSetup: ['id'],
  readSetup: [],
  applySetup: ['mode'],
} satisfies Record<keyof Backend, string[]>;

const command = (method: string) => method.replace(/[A-Z]/g, (c) => '_' + c.toLowerCase());

/** The program itself. Tests give the stores a stand-in instead. */
export const backend = Object.fromEntries(
  Object.entries(ARGUMENTS).map(([method, names]) => [
    method,
    (...values: unknown[]) =>
      invoke(command(method), Object.fromEntries(names.map((name, i) => [name, values[i]]))),
  ])
) as unknown as Backend;

/** What the program tells the pages without being asked. */
export interface Events {
  snapshot: Snapshot;
  /** Live values by address. Null while you aren't wearing the avatar. */
  readings: Record<string, OscValue> | null;
  /** Addresses that changed since pickStart, newest first. Null when the avatar changed. */
  picked: string[] | null;
}

export const on = <K extends keyof Events>(
  event: K,
  handler: (payload: Events[K]) => void
): Promise<UnlistenFn> => listen<Events[K]>(event, ({ payload }) => handler(payload));
