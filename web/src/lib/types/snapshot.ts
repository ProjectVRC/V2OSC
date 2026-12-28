import type { Control, Preset } from './avatar.js';
import type { AutoRule, ChatRow, GroupKey, Settings, TriggerKey } from './profile.js';

export interface LogEntry {
  time: string;
  /** What was heard, or "" when it wasn't a voice command. */
  said: string;
  result: string;
}

/** What VRChat last reported about you. */
export interface LiveState {
  states: Record<string, boolean>;
  height: number | null;
  scaling: boolean;
}

/** Everything the pages show. Sent as the `snapshot` event whenever something in it changed. */
export interface Snapshot {
  /** Goes up with each snapshot made. One with a lower number than the last is out of date. */
  seq: number;
  /** How often VRCX's database has been read since the start. */
  vrcxReads: number;
  release: string;
  /** The folder the Python settings came from. */
  importedFrom: string | null;
  /** The line beside the command box. */
  message: string;
  /** Record is recording one command. */
  recording: boolean;
  /** `loaded` is false while VRChat hasn't written the avatar's file. */
  avatar: { id: string; name: string; loaded: boolean } | null;
  controls: (Control & { value: boolean | number | null })[];
  presets: Preset[];
  settings: Settings;
  heard: string;
  notice: string;
  log: LogEntry[];
  /** Names that more than one thing answers to. */
  clashes: string[];
  live: LiveState;
  status: {
    game: boolean;
    port: string;
    /** Another program taking voice commands, in words. */
    rival: string;
    /** Words the recognizer doesn't know. */
    warn: string[];
    /** "ok", or why the microphone isn't listening. */
    mic: string;
    sound: string;
    whisper: string;
  };
  /** The system's default microphone and speaker. */
  defaults: [string, string];
}

export interface GamePage {
  groups: {
    key: GroupKey;
    title: string;
    on: boolean;
    commands: { say: string; taken: boolean }[];
  }[];
  chat: (ChatRow & { problem: string })[];
  sound: boolean;
  height: number | null;
  announce: { on: boolean; hide: boolean; nickname: string; icon: string; hidden_line: string };
  auto: (AutoRule & { key: TriggerKey; state: string; starts: string; ends: string })[];
  live: LiveState;
  wearing: boolean;
  /** The presets of the avatar you're wearing. */
  here: string[];
  /** Every preset on any avatar. */
  presets: string[];
}
