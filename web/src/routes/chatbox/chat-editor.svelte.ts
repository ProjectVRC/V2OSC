import { appState } from '#lib/state/app-state.svelte.js';
import { inOrder, openGamePage } from '#lib/state/game-state.svelte.js';
import type { ChatRow, GamePage } from '#lib/types/index.js';
import { messageOf } from '#lib/utils/error.js';

export type EditedRow = GamePage['chat'][number];

/** How long after you stop typing it saves. Closing the app loses next to nothing. */
const PAUSE = 400;

/**
 * The saved messages, which save by themselves while you edit them. It outlives the page: what you
 * typed is saved after you leave, and a draft that couldn't be saved is still here when you return.
 */
export class ChatEditor {
  rows = $state<EditedRow[]>([]);
  sound = $state(false);
  /** "Saved ✓", beside the title. */
  status = $state('');
  /** What went wrong, or what the program answered. */
  note = $state('');

  /** The rows here are newer than what the program has, because saving them failed. */
  #unsaved = false;
  #edits = 0;
  #visit = 0;
  #timer: ReturnType<typeof setTimeout> | undefined;

  async open(): Promise<GamePage> {
    const visit = ++this.#visit;
    this.flush();
    const page = await openGamePage();
    if (visit !== this.#visit) return page;
    if (!this.#unsaved) {
      this.rows = page.chat;
      this.sound = page.sound;
    }
    this.status = '';
    this.note = this.#unsaved ? 'Not saved yet. Trying again…' : '';
    if (this.#unsaved) this.#soon();
    return page;
  }

  /** Saves what you typed now, rather than when you've stopped for a moment. */
  flush() {
    if (this.#timer !== undefined) this.#save();
  }

  type(row: EditedRow, change: Partial<ChatRow>) {
    Object.assign(row, change);
    this.#soon();
  }

  /** There is nothing to save until you type in it. */
  add() {
    this.rows.push({ say: '', text: '', problem: '' });
  }

  remove(row: EditedRow) {
    this.rows.splice(this.rows.indexOf(row), 1);
    this.#changed();
    this.#save();
  }

  setSound(on: boolean) {
    this.sound = on;
    this.#changed();
    this.#save();
  }

  #changed() {
    this.#edits++;
    this.status = '';
  }

  #soon() {
    this.#changed();
    clearTimeout(this.#timer);
    this.#timer = setTimeout(() => this.#save(), PAUSE);
  }

  #save() {
    clearTimeout(this.#timer);
    this.#timer = undefined;
    void inOrder(() => this.#send()).catch((error) => {
      this.#unsaved = true;
      this.status = '';
      this.note = `Couldn't save: ${messageOf(error)}. Your messages are still here.`;
    });
  }

  async #send() {
    const sending = this.#edits; // "Saved" is only true if nothing changed since this copy was sent
    const sent = this.rows.filter((row) => row.say.trim() || row.text.trim());
    const saved = await appState.api.saveChat(
      sent.map(({ say, text }) => ({ say, text })),
      this.sound
    );
    this.#unsaved = false;
    for (const row of this.rows) row.problem = saved[sent.indexOf(row)]?.problem ?? '';
    this.note = '';
    this.status = sending === this.#edits ? 'Saved ✓' : '';
  }
}

export const chatEditor = new ChatEditor();
