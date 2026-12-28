import { appState } from '#lib/state/app-state.svelte.js';
import { inOrder } from '#lib/state/game-state.svelte.js';
import type { GamePage, TriggerKey } from '#lib/types/index.js';

/** The "put things back" choice, which no preset can be called. */
export const RESTORE = '\u0001restore';

type Option = [value: string, text: string];

/** The presets that run by themselves when you go AFK, sit down or mute, and when that ends. */
export class AutoPreset {
  readonly key: TriggerKey;
  readonly starts: string;
  readonly ends: string;
  /** What you can choose. A preset that was chosen but is deleted stays in the list. */
  readonly startOptions: Option[];
  readonly endOptions: Option[];
  start = $state('');
  end = $state('');
  restore = $state(false);
  readonly #here: string[] | null;
  #failed = $state(false);
  #changes = 0;

  constructor(rule: GamePage['auto'][number], page: GamePage) {
    this.key = rule.key;
    this.starts = rule.starts;
    this.ends = rule.ends;
    this.start = rule.start;
    this.end = rule.end;
    this.restore = rule.restore;
    this.#here = page.wearing ? page.here.map((name) => name.toLowerCase()) : null;
    const options = (current: string, ...first: Option[]): Option[] => {
      const list = [...first, ...page.presets.map((name): Option => [name, name])];
      if (!list.some(([value]) => value === current)) list.push([current, `${current} (deleted)`]);
      return list;
    };
    this.startOptions = options(this.start, ['', 'Nothing']);
    this.endOptions = options(this.ending, ['', 'Nothing'], [RESTORE, 'Put things back']);
  }

  get ending(): string {
    return this.restore ? RESTORE : this.end;
  }

  /** Why it won't run as chosen, or "". */
  get problem(): string {
    if (this.#failed) return "Couldn't save that. Try again.";
    const here = this.#here;
    if (!here) return '';
    const chosen = [this.start, this.end].filter(
      (name, i, both) => name && both.indexOf(name) === i
    );
    const count = (name: string) => here.filter((other) => other === name.toLowerCase()).length;
    const twice = chosen.filter((name) => count(name) > 1);
    if (twice.length)
      return `This avatar has two presets called ${twice.join(', ')}, so neither runs. Rename one.`;
    const lost = chosen.filter((name) => !count(name));
    return lost.length ? `The avatar you're wearing doesn't have: ${lost.join(', ')}` : '';
  }

  chooseStart(value: string) {
    this.start = value;
    return this.#save();
  }

  chooseEnd(value: string) {
    this.restore = value === RESTORE;
    this.end = this.restore ? '' : value;
    return this.#save();
  }

  async #save() {
    this.#failed = false;
    const mine = ++this.#changes;
    const { key, start, end, restore } = this;
    try {
      await inOrder(() => appState.api.setAuto(key, start, end, restore));
    } catch {
      // A newer choice carries this one too, so only its own result counts.
      if (mine === this.#changes) this.#failed = true;
    }
  }
}
