/** The types an avatar parameter can have in VRChat's OSC files. */
export type ParameterType = 'Bool' | 'Int' | 'Float';

/** What VRChat reports for an address. */
export type OscValue = boolean | number | string | null;

/** One thing an avatar lets us change. */
export interface Parameter {
  param: string;
  /** The parameter without its VRCFury tag, which stays the same after an upload. */
  key: string;
  index: number;
  type: ParameterType;
  address: string;
  /** Its menu path and name, e.g. "Clothes › Hat". */
  label: string;
}

/** A toggle, slider or number with the names that change it. */
export interface Control extends Omit<Partial<Parameter>, 'param'> {
  /** Empty for a control you just added and haven't pointed at anything yet. */
  param: string;
  name: string;
  also: string[];
  menu: string;
  /** The menu's own name, before you renamed it. */
  menu_was?: string;
  /** False when voice may not use it. */
  use?: boolean;
  main?: boolean;
  inverted?: boolean;
  /** Added by you, rather than found in the avatar's menus. */
  custom?: boolean;
  /** Its settings apply on every avatar that has it. */
  shared?: boolean;
  removed?: boolean;
  /** The name follows the avatar's file. */
  auto?: boolean;
  chosen?: boolean;
  /** The parameter it is set for all avatars under, which can have another tag. Send it back. */
  source?: string;
  /** Other parameters that change along with it, as saved. */
  extra?: string[];
  /** Where each saved extra is on this avatar. */
  more?: { saved: string; param: string }[];
}

export interface PresetStep {
  param: string;
  value: boolean | number;
  int?: boolean;
  /** The control's name, to find it on other avatars. */
  name?: string;
  source?: string;
}

export interface Preset {
  name: string;
  also: string[];
  steps: PresetStep[];
  /** Used on every avatar. */
  global?: boolean;
  /** Steps for things this avatar doesn't have. */
  elsewhere?: PresetStep[];
  shown?: Record<string, unknown>;
}

/** An avatar with your names and presets applied. */
export interface EditorData {
  id: string;
  name: string;
  params: Parameter[];
  controls: Control[];
  presets: Preset[];
}

/** A row as the page was given it. */
export type ShownRow = Pick<Control, 'param' | 'name' | 'source'>;

/** What a save has to know besides the rows themselves. */
export interface SaveActions {
  dragged?: boolean;
  presets_dragged?: boolean;
  /** Shared controls you deleted, which go from every avatar. */
  deleted?: string[];
  /** The rows you started from, so what changed since isn't undone by an older page. */
  shown?: ShownRow[];
}

/** A row on the Avatars page. Dates are ISO text, or "" when unknown. */
export interface LibraryAvatar {
  id: string;
  name: string;
  /** The names that make it worn by voice, comma separated. */
  voice: string;
  suggestion: string;
  saved: boolean;
  uploaded: string;
  updated: string;
  author: string;
  lastWorn: string;
  own: boolean;
  favorite: boolean;
}
