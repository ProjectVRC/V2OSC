export type SoundName = 'heard' | 'asleep' | 'done' | 'failed' | 'error';

export interface Settings {
  wake: string;
  /** Wake word before each command, or stay awake after it. */
  mode: 'each' | 'stay';
  mic: string;
  speaker: string;
  theme: string;
  size: string;
  sort: string;
  /** Column widths you dragged, by name. */
  widths: Record<string, number>;
  /** Seconds to stay awake. */
  wait: number;
  forever: boolean;
  stay_commands: boolean;
  volume: number;
  whisper: boolean;
  remote: boolean;
  retryRemote: boolean;
  feedback: boolean;
  listening: boolean;
  fix_files: boolean;
  use_vrcx: boolean;
  use_vrcxd: boolean;
  vrcx_path: string;
  vrcxdOrigin: string;
  sttOrigin: string | null;
  ttsOrigin: string | null;
  skip_welcome: boolean;
  sound_heard: boolean;
  sound_asleep: boolean;
  sound_done: boolean;
  sound_failed: boolean;
  sound_error: boolean;
}

export type TriggerKey = 'afk' | 'sit' | 'mute';
export type GroupKey = 'camera' | 'chat' | 'size' | 'mute' | 'safe' | 'moves';

export interface AutoRule {
  start: string;
  end: string;
  /** Put back what the start preset changed, instead of running another. */
  restore: boolean;
}

export interface ChatRow {
  say: string;
  text: string;
}
