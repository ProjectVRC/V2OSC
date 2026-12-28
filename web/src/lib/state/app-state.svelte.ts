import { backend, on } from '#lib/api/index.js';
import type { Backend, Providers, Settings, Snapshot } from '#lib/types/index.js';
import { logged, messageOf } from '#lib/utils/error.js';

/** What the program last told the pages, and the way to ask it for things. */
class AppState {
  api: Backend = backend;
  snapshot = $state.raw<Snapshot | null>(null);
  providers = $state.raw<Providers | null>(null);
  /** Why the page couldn't start. */
  failed = $state('');

  /** The snapshot, for components that are only shown when there is one. */
  get current(): Snapshot {
    if (!this.snapshot) throw new Error('V2OSC has not started yet');
    return this.snapshot;
  }

  get settings(): Settings {
    return this.current.settings;
  }

  /** Returns what stops listening to the program again. */
  async start(): Promise<() => void> {
    let stop: (() => void) | undefined;
    try {
      stop = await on('snapshot', (snapshot) => this.#take(snapshot));
      // Without them everything else still works, and they are tried again next time.
      await logged(this.#adoptAliases());
      this.providers = await this.api.providers();
      await this.refresh();
      return stop;
    } catch (error) {
      stop?.();
      this.failed = messageOf(error);
      throw error;
    }
  }

  /** Early versions kept voice names in the browser. */
  async #adoptAliases() {
    const keys = Object.keys(localStorage).filter((key) => key.startsWith('alias:'));
    if (!keys.length) return;
    await this.api.adoptAliases(
      Object.fromEntries(keys.map((key) => [key.slice(6), localStorage.getItem(key) ?? '']))
    );
    keys.forEach((key) => localStorage.removeItem(key));
  }

  /** Right after a change, rather than when the program next says so. */
  async refresh() {
    this.#take(await this.api.state());
  }

  /** Answers and events can overtake each other, and an old one must not replace a newer one. */
  #take(snapshot: Snapshot) {
    if (this.snapshot && snapshot.seq < this.snapshot.seq) return;
    this.snapshot = snapshot;
  }

  /**
   * Does something and shows how things are afterwards, also when it failed. False if it did: the
   * program has then said why beside the command box, so there is nothing to catch.
   */
  async act(work: () => Promise<unknown>): Promise<boolean> {
    let done = true;
    try {
      await work();
    } catch (error) {
      console.error(error);
      done = false;
    }
    await logged(this.refresh());
    return done;
  }

  setSetting<K extends keyof Settings>(key: K, value: Settings[K]): Promise<boolean> {
    return this.act(() => this.api.setSetting(key, value));
  }
}

export const appState = new AppState();
