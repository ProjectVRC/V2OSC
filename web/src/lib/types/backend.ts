import type {
  Control,
  EditorData,
  LibraryAvatar,
  OscValue,
  Preset,
  PresetStep,
  SaveActions,
} from './avatar.js';
import type { ChatRow, GroupKey, Settings, SoundName, TriggerKey } from './profile.js';
import type { MergeMode, SetupSummary } from './setup-file.js';
import type { GamePage, Snapshot } from './snapshot.js';

/** The speech services and VRCXD server that are set up, by address. "" when there is none. */
export interface Providers {
  stt: string;
  tts: string;
  localWhisper: boolean;
  vrcxd: { origin: string; problem: string };
}

/** What came back from a save. `editor` is the saved copy, which replaces the edited one. */
export interface SaveReply {
  ok: boolean;
  warning: string;
  editor: EditorData | null;
}

export interface VrcxStatus {
  path: string | null;
  installed: boolean;
  problem: string;
  /** You chose the file yourself. */
  chosen: boolean;
  text: string;
}

/** Python settings that were found, waiting for you to say yes. */
export interface PythonSettings {
  setups: number;
  importedFrom: string;
}

/**
 * Everything the pages can ask the program for. Each method is a Tauri command of the same name in
 * snake case, see src/commands.rs. A method that promises a string shows it to you, also when it is
 * a problem. The others reject with the text of what went wrong.
 */
export interface Backend {
  providers(): Promise<Providers>;
  /** Voice names early versions kept in the browser. Yours in the profile stay. */
  adoptAliases(aliases: Record<string, string>): Promise<void>;

  /** The same as the `snapshot` event, for right after a change. */
  state(): Promise<Snapshot>;
  setSetting<K extends keyof Settings>(key: K, value: Settings[K]): Promise<boolean>;
  listenAnyway(): Promise<boolean>;
  clearLog(): Promise<void>;

  /** Runs a typed command, which must start with the wake word unless it's awake. */
  submit(text: string): Promise<void>;
  /** Starts recording one command, or stops and uses it. */
  record(): Promise<void>;
  undo(): Promise<void>;

  avatars(): Promise<LibraryAvatar[]>;
  picture(id: string): Promise<string | null>;
  wear(id: string): Promise<string>;
  /** "" or why the name can't be used. */
  setVoiceName(id: string, text: string): Promise<string>;

  /** Null when the avatar's file can't be read. */
  editor(id: string): Promise<EditorData | null>;
  /**
   * The edited rows after "Reset names": the automatic names again, in your order. Controls you added
   * and rows set to All avatars stay as they are. Nothing is saved. Null as for `editor`.
   */
  defaults(id: string, controls: Control[]): Promise<Control[] | null>;
  save(
    id: string,
    controls: Control[],
    presets: Preset[],
    actions: SaveActions
  ): Promise<SaveReply>;
  /**
   * Renames the menu shown as `menu` on this avatar, everywhere it is. "" gives it its own name back.
   * `name` is what it is called now, and `warning` why that isn't what you asked for.
   */
  renameMenu(
    id: string,
    menu: string,
    name: string
  ): Promise<{ name: string; warning: string; editor: EditorData | null }>;
  /** Sends the `readings` event for this avatar from now on, and at once. Null stops it. */
  watchReadings(id: string | null): Promise<void>;
  /** What VRChat reports by parameter, as the controls show it. Null when it isn't worn. */
  currentValues(id: string): Promise<Record<string, OscValue> | null>;
  press(id: string, param: string, value: boolean | number): Promise<void>;
  tryParam(id: string, param: string, extra: string[]): Promise<string>;
  applyPreset(
    id: string,
    name: string,
    steps: PresetStep[],
    extras: Record<string, string[]> | null
  ): Promise<{ ok: boolean; message: string }>;

  /**
   * Watches for what you flip in VRChat and sends it as the `picked` event. "" once it started, or
   * why it can't.
   */
  pickStart(id: string, known: string[]): Promise<string>;
  pickStop(): Promise<void>;

  gamePage(): Promise<GamePage>;
  gamePress(phrase: string): Promise<string>;
  setZoom(value: number): Promise<string>;
  saveHeight(value: number | null): Promise<string>;
  setGroup(key: GroupKey, on: boolean): Promise<void>;
  setAnnounce(on: boolean, nickname: string, hide: boolean): Promise<void>;
  sendChat(text: string): Promise<string>;
  saveChat(rows: ChatRow[], sound: boolean): Promise<GamePage['chat']>;
  setAuto(key: TriggerKey, start: string, end: string, restore: boolean): Promise<void>;

  microphones(): Promise<string[]>;
  speakers(): Promise<string[]>;
  playSound(name: SoundName): Promise<void>;

  vrcxStatus(): Promise<VrcxStatus>;
  /** "" when saved, null when nothing was chosen, otherwise why the old choice was kept. */
  chooseVrcx(forget: boolean): Promise<string | null>;
  /** The line about VRCXD on the Permissions page. */
  vrcxdNote(): Promise<string>;
  /** The avatars again once VRCXD has something new, else null. */
  vrcxdRefresh(): Promise<LibraryAvatar[] | null>;

  /** Asks for the Python app's folder. Null when nothing was chosen. Nothing changes yet. */
  choosePython(): Promise<PythonSettings | null>;
  /** Imports what choosePython found, after a backup. The page has to reload afterwards. */
  importPython(): Promise<void>;
  /** What was saved, or "" when the dialog was cancelled. "" as id exports everything. */
  exportSetup(id: string): Promise<string>;
  /** Null when the dialog was cancelled. Nothing changes until applySetup. */
  readSetup(): Promise<SetupSummary | null>;
  /** Merges the file from readSetup. The page has to reload afterwards. */
  applySetup(
    mode: MergeMode
  ): Promise<{ summary: SetupSummary; backup: string | null; paused: boolean }>;
}
