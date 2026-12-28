import { on } from '#lib/api/index.js';
import { appState } from '#lib/state/app-state.svelte.js';
import type { Parameter } from '#lib/types/index.js';
import { logged, messageOf } from '#lib/utils/error.js';
import { folderOf, wordsOf, type Offer } from './picker.js';

// The program watches for one picker at a time and may handle calls out of order, so each waits for
// the one before. A stop can then never overtake its own start, nor end the next one.
let last: Promise<unknown> = Promise.resolve();
function inTurn<T>(call: () => Promise<T>): Promise<T> {
  const result = last.then(call);
  last = result.catch(() => undefined);
  return result;
}

/** What the picker shows and has picked, also while it follows what you flip in VRChat. */
export class PickerState {
  readonly offer: Offer;
  readonly #avatar: string;

  query = $state('');
  folder = $state('');
  note = $state('');
  picked = $state.raw<Parameter[]>([]);
  /** Following what you flip in VRChat. */
  looking = $state(false);
  /** What you flipped, listed instead of a folder. Stays listed once you've chosen from it. */
  flipped = $state.raw<Parameter[]>([]);

  readonly #words = $derived(wordsOf(this.query));
  readonly #matching = $derived.by(() =>
    this.offer.free.filter((p) => this.offer.matches(p, this.#words))
  );
  /** The list has rows from more than one folder, so they say which. */
  readonly mixed = $derived(this.#words.length > 0 || this.flipped.length > 0);
  readonly list = $derived.by(() => {
    if (this.flipped.length) return this.flipped;
    if (this.#words.length) return this.#matching;
    return this.offer.free.filter((p) => folderOf(p) === this.folder);
  });
  /** The folders with something that matches the search. */
  readonly folders = $derived.by(() => {
    const byFolder = Map.groupBy(this.#matching, folderOf);
    return this.offer.folders.flatMap((name) => {
      const count = byFolder.get(name)?.length;
      return count ? [{ name, count, open: !this.mixed && name === this.folder }] : [];
    });
  });

  #starting = false;
  #round = 0;
  #listening: Promise<() => void> | undefined;
  #seen = '';
  /** What flipping has ticked already, so unticking sticks. */
  #ticked: Parameter[] = [];

  constructor(avatar: string, offer: Offer) {
    this.#avatar = avatar;
    this.offer = offer;
    this.folder = offer.folder;
    this.picked = offer.picked;
  }

  search(text: string) {
    this.stop();
    this.flipped = [];
    this.query = text;
  }

  openFolder(name: string) {
    this.search('');
    this.folder = name;
  }

  choose(p: Parameter) {
    if (!this.offer.adding) this.picked = [p];
    else if (this.picked.includes(p)) this.picked = this.picked.filter((other) => other !== p);
    else this.picked = [...this.picked, p];
    // You've chosen, so the list mustn't change under you.
    const { folder } = this;
    this.stop();
    if (!this.flipped.length) this.folder = folder;
  }

  /** Enter takes the only match. False when there are more, or none. */
  takeOnlyMatch(): boolean {
    if (!this.#words.length || this.list.length !== 1) return false;
    const [only] = this.list;
    if (!this.offer.adding) this.picked = [only];
    else if (!this.picked.includes(only)) this.picked = [...this.picked, only];
    return true;
  }

  async toggleLooking() {
    if (this.looking || this.#starting) {
      this.stop();
      this.flipped = [];
    } else {
      await this.#start();
    }
  }

  /** Every way of closing or leaving the picker has to come here. */
  stop() {
    const was = this.looking || this.#starting;
    this.looking = this.#starting = false;
    this.#round++;
    if (!was) return;
    this.#stopListening();
    void logged(inTurn(() => appState.api.pickStop()));
    this.note = '';
    if (this.picked.length) this.folder = folderOf(this.picked[0]);
  }

  #stopListening() {
    void this.#listening?.then(
      (stop) => stop(),
      () => undefined
    );
    this.#listening = undefined;
  }

  async #start() {
    const mine = ++this.#round;
    this.#starting = true;
    // The first flip can be reported before we hear that the program has started.
    const early: (string[] | null)[] = [];
    let problem: string;
    try {
      this.#listening = inTurn(() =>
        on('picked', (addresses) => {
          if (mine !== this.#round) return;
          if (this.looking) this.#heard(addresses);
          else early.push(addresses);
        })
      );
      await this.#listening;
      if (mine !== this.#round) return; // closed or typed meanwhile
      const known = this.offer.params.map((p) => p.address);
      problem = await inTurn(() => appState.api.pickStart(this.#avatar, known));
    } catch (error) {
      problem = messageOf(error);
    }
    if (mine !== this.#round) return;
    this.#starting = false;
    if (problem) {
      this.#stopListening();
      this.note = problem;
      return;
    }
    this.looking = true;
    this.flipped = [];
    this.#seen = '';
    this.#ticked = [];
    this.query = '';
    this.note =
      (this.offer.adding
        ? 'Waiting… now flip what you want to add in your VRChat menu.'
        : 'Waiting… now flip the toggle in your VRChat menu.') +
      (appState.current.status.game ? '' : " (VRChat doesn't seem to be connected.)");
    // Each report has everything since the start, so only the newest counts.
    const newest = early.at(-1);
    if (newest !== undefined) this.#heard(newest);
  }

  #heard(addresses: string[] | null) {
    if (!addresses) {
      this.stop();
      this.flipped = [];
      this.note = 'The avatar changed or reloaded. Press “Pick it in game” again.';
      return;
    }
    const all = addresses.flatMap((a) => this.offer.params.find((p) => p.address === a) ?? []);
    const seen = all.map((p) => p.param).join('\n');
    if (seen === this.#seen) return;
    this.#seen = seen;
    const found = all.filter((p) => this.offer.free.includes(p));
    this.flipped = found;
    if (!found.length) {
      if (all.length) this.note = this.offer.why(all[0]);
    } else if (this.offer.adding) {
      const fresh = found.filter((p) => !this.#ticked.includes(p));
      this.#ticked.push(...fresh);
      this.picked = [...this.picked, ...fresh.filter((p) => !this.picked.includes(p))];
      this.note = `Ticked what you flipped (${found.length}). Flip more, click to untick, or press Add.`;
    } else {
      this.picked = found.length === 1 ? found : [];
      this.note =
        found.length === 1
          ? `Got it: ${found[0].label}`
          : `${found.length} things changed. Click the one you meant.`;
    }
  }
}
