import { untrack } from 'svelte';
import { SvelteMap } from 'svelte/reactivity';
import { appState } from './app-state.svelte.js';

const pictures = new SvelteMap<string, string>();
let asked: Record<string, boolean> = {};
// Read by load(), so pictures that are on the page are asked for again after clear().
let round = $state(0);

// Snapshots come all the time, so whoever shows a picture mustn't depend on all of them.
const databaseReads = () => untrack(() => appState.snapshot?.vrcxReads);

/** Avatar pictures by id, asked for once each. */
export const picturesState = {
  get: (id: string) => pictures.get(id),
  async load(id: string) {
    const mine = round;
    if (!id || asked[id]) return;
    asked[id] = true;
    const reads = databaseReads();
    const url = await appState.api.picture(id).catch(() => null);
    if (mine !== round) return; // the source changed meanwhile
    if (url) pictures.set(id, url);
    else {
      delete asked[id];
      // VRCX's database, which says where pictures are, was read while we waited.
      if (reads !== databaseReads()) await picturesState.load(id);
    }
  },
  /** After the source of the pictures changed. */
  clear() {
    round++;
    asked = {};
    pictures.clear();
  },
};
