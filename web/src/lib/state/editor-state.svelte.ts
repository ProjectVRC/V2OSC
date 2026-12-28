import type {
  Control,
  EditorData,
  OscValue,
  Preset,
  SaveActions,
  SaveReply,
  ShownRow,
} from '#lib/types/index.js';
import { messageOf } from '#lib/utils/error.js';
import { appState } from './app-state.svelte.js';
import { libraryState } from './library-state.svelte.js';

/**
 * The avatar being edited, shared by Edit toggles and Presets: one Save covers both.
 *
 * `editing` is deeply reactive, so change its rows in place and call `changed()`. Compare rows only
 * with rows read from `editing`: an object you push gets wrapped, so read it back before selecting.
 */
class EditorState {
  editing = $state<EditorData | null>(null);
  /** Live values by address, while you're wearing the avatar being edited. */
  readings = $state.raw<Record<string, OscValue> | null>(null);
  error = $state('');
  dirty = $state(false);
  /** Nothing on the old avatar can be typed into while the next one loads. */
  loading = $state(false);
  /** Nothing can be typed into the copy that is about to be replaced. */
  saving = $state(false);
  /** What the Save button says for a moment afterwards. */
  saveResult = $state<'saved' | 'failed' | null>(null);
  note = $state('');
  /** How many pages show `note`. */
  headers = 0;

  /** "all", "added", "removed" or "menu:<name>". */
  category = $state('');
  selectedControl = $state.raw<Control | null>(null);
  selectedPreset = $state.raw<Preset | null>(null);

  #actions: SaveActions = {};
  #shown: ShownRow[] = [];
  #revision = 0;
  #opening = 0;
  #resultTimer: ReturnType<typeof setTimeout> | undefined;

  get worn() {
    return !!this.editing && appState.snapshot?.avatar?.id === this.editing.id;
  }

  changed(actions: SaveActions = {}) {
    this.dirty = true;
    this.#revision++;
    Object.assign(this.#actions, actions);
  }

  /** A shared control you deleted, which goes from every avatar on Save. */
  deletedShared(param: string) {
    (this.#actions.deleted ??= []).push(param);
  }

  /** Cancels an avatar that is still loading, because you went somewhere else. */
  cancelOpening() {
    this.#opening++;
    this.loading = false;
  }

  /** False when it was cancelled, by you or by opening another one meanwhile. */
  async open(id: string): Promise<boolean> {
    if (this.dirty && !window.confirm('Discard unsaved changes?')) return false;
    const request = ++this.#opening;
    this.loading = true;
    let data: EditorData | null;
    try {
      [data] = await Promise.all([appState.api.editor(id), libraryState.load()]);
    } finally {
      if (request === this.#opening) this.loading = false;
    }
    if (request !== this.#opening) return false;
    // The same avatar again is still being watched, and its values are only sent when they change.
    if (data?.id !== this.editing?.id) this.readings = null;
    this.editing = data;
    this.error = data
      ? ''
      : "Couldn't read that avatar's file. Switch to it in VRChat, then try again.";
    this.dirty = false;
    this.#remember(data);
    this.#actions = {};
    this.note = '';
    this.saveResult = null;
    this.selectedControl = this.selectedPreset = null;
    this.category = '';
    return true;
  }

  /** Beside the Save button, unless you left the page it is about. */
  say(note: string) {
    if (this.headers) this.note = note;
  }

  /** Keeps the page from being changed while the program works on what is in it. */
  async locked<T>(work: () => Promise<T>): Promise<T> {
    this.saving = true;
    try {
      return await work();
    } finally {
      this.saving = false;
    }
  }

  async save() {
    const current = this.editing;
    if (!current) return;
    if (current.controls.some((c) => c.custom && !c.removed && (!c.param || !c.name.trim()))) {
      window.alert('Each control you added needs a name and something to control.');
      return;
    }
    const unfinished = current.presets.find(
      (p) => !p.name.trim() || !(p.steps.length || (p.global && p.elsewhere?.length))
    );
    if (unfinished) {
      this.selectedPreset = unfinished;
      window.alert('Each preset needs a name and at least one thing to change.');
      return;
    }
    const sent = this.#revision;
    const { controls, presets } = $state.snapshot(current) as EditorData;
    let reply: SaveReply;
    try {
      reply = await this.locked(() =>
        appState.api.save(current.id, controls, presets, {
          dragged: false,
          presets_dragged: false,
          deleted: [],
          ...this.#actions,
          shown: this.#shown,
        })
      );
    } catch (error) {
      reply = {
        ok: false,
        warning: `Couldn't save: ${messageOf(error)}. Your changes are still here, so try again.`,
        editor: null,
      };
    }
    // Also when you went on changing things: the next save starts from this one.
    if (reply.ok && reply.editor && this.editing === current) this.#remember(reply.editor);
    if (reply.ok && sent === this.#revision && this.editing === current) {
      this.dirty = false;
      if (reply.editor) this.adopt(reply.editor);
    }
    this.saveResult = reply.ok ? 'saved' : 'failed';
    clearTimeout(this.#resultTimer);
    this.#resultTimer = setTimeout(() => (this.saveResult = null), 2000);
    // An alert when you moved to another page meanwhile.
    if (reply.ok || this.headers) this.say(reply.warning);
    else window.alert(reply.warning);
  }

  #remember(data: EditorData | null) {
    this.#shown = (data?.controls ?? []).map(({ param, name, source }) => ({
      param,
      name,
      source,
    }));
  }

  /** Swaps in the saved copy, keeping the same toggle and preset selected. */
  adopt(data: EditorData) {
    const param = this.selectedControl?.param;
    const preset = this.selectedPreset;
    this.editing = data;
    this.#remember(data);
    this.#actions = {};
    this.selectedControl = this.editing.controls.find((c) => c.param === param) ?? null;
    this.selectedPreset =
      (preset &&
        this.editing.presets.find(
          (p) => p.name === preset.name.trim() && !!p.global === !!preset.global
        )) ??
      null;
  }
}

export const editorState = new EditorState();
