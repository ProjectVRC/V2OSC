import type { LibraryAvatar } from '#lib/types/index.js';
import { appState } from './app-state.svelte.js';

/** The avatars VRChat has files for, as the Avatars page and the editors' picker list them. */
class LibraryState {
  avatars = $state.raw<LibraryAvatar[]>([]);
  vrcxdNote = $state('');

  async load() {
    this.avatars = await appState.api.avatars();
  }

  /** "" or why the name can't be used. Either way it stays as you typed it. */
  setVoiceName(avatar: LibraryAvatar, text: string): Promise<string> {
    avatar.voice = text;
    // The list may have been read again while you were typing.
    const latest = this.avatars.find((a) => a.id === avatar.id);
    if (latest) latest.voice = text;
    return appState.api.setVoiceName(avatar.id, text);
  }

  /** Asks VRCXD without making any page wait. */
  async readVrcxd() {
    const reading = appState.api.vrcxdRefresh();
    this.vrcxdNote = await appState.api.vrcxdNote();
    const list = await reading;
    if (list) this.avatars = list;
    this.vrcxdNote = await appState.api.vrcxdNote();
  }
}

export const libraryState = new LibraryState();
