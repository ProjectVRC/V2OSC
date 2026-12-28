import type { GamePage, GroupKey } from '#lib/types/index.js';
import { messageOf } from '#lib/utils/error.js';
import { appState } from './app-state.svelte.js';

let last: Promise<unknown> = Promise.resolve();

/**
 * Saves of the VRChat, Chatbox and Automatic pages go one at a time and in order, so an older copy
 * can't land on top of a newer one.
 */
export function inOrder<T>(save: () => Promise<T>): Promise<T> {
  const saving = last.then(save);
  last = saving.catch(() => {});
  return saving;
}

/** What those three pages show, once everything you changed before opening one is saved. */
export const openGamePage = (): Promise<GamePage> => inOrder(() => appState.api.gamePage());

/** What the program answered, or why it couldn't. Either way it's for you to read. */
export const answer = (asked: Promise<string>): Promise<string> => asked.catch(messageOf);

/** Whether one group of game commands is listened for. */
export class GroupVoice {
  readonly key: GroupKey;
  on = $state(false);

  constructor(group: { key: GroupKey; on: boolean }) {
    this.key = group.key;
    this.on = group.on;
  }

  async set(on: boolean) {
    this.on = on;
    try {
      await inOrder(() => appState.api.setGroup(this.key, on));
      await appState.refresh();
    } catch {
      window.alert("Couldn't save that, so nothing has changed.");
      // Asked rather than flipped back, because you may have clicked again meanwhile.
      const page = await openGamePage().catch(() => null);
      this.on = page?.groups.find((group) => group.key === this.key)?.on ?? !on;
    }
  }
}
