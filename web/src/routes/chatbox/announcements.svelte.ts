import { appState } from '#lib/state/app-state.svelte.js';
import { inOrder } from '#lib/state/game-state.svelte.js';
import type { GamePage } from '#lib/types/index.js';

type Announce = GamePage['announce'];

/** Whether and how the chatbox says what V2OSC did. */
export class Announcements {
  on = $state(false);
  hide = $state(false);
  nickname = $state('');
  readonly #icon: string;
  readonly #hiddenLine: string;
  #saved: { on: boolean; hide: boolean };
  #changes = 0;

  constructor(announce: Announce) {
    const { on, hide, nickname, icon, hidden_line } = announce;
    this.on = on;
    this.hide = hide;
    this.nickname = nickname;
    this.#icon = icon;
    this.#hiddenLine = hidden_line;
    this.#saved = { on, hide };
  }

  get preview(): string {
    const { wake } = appState.settings;
    const name = this.nickname.trim() || wake.charAt(0).toUpperCase() + wake.slice(1);
    return `${this.#icon} ${name} >> ${this.hide ? this.#hiddenLine : 'Glasses on'}`;
  }

  /** "", or what to tell you when it wasn't saved. The switches then go back, your nickname stays. */
  async save(change: Partial<Pick<Announce, 'on' | 'hide' | 'nickname'>>): Promise<string> {
    Object.assign(this, change);
    const mine = ++this.#changes;
    const { on, hide, nickname } = this;
    try {
      await inOrder(() => appState.api.setAnnounce(on, nickname, hide));
      this.#saved = { on, hide };
      return '';
    } catch {
      // A newer change is still on its way, and carries this one too.
      if (mine === this.#changes) Object.assign(this, this.#saved);
      return "Couldn't save that. Try again.";
    }
  }
}
