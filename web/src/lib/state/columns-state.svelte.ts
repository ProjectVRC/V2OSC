import { logged } from '#lib/utils/error.js';
import { SvelteMap } from 'svelte/reactivity';
import { appState } from './app-state.svelte.js';

export type ColumnName = 'nav' | 'editLeft' | 'editRight' | 'presetLeft' | 'presetRight';

/** Narrowest and widest. A width you haven't dragged comes from app.css. */
const LIMITS: Record<ColumnName, [number, number]> = {
  nav: [150, 360],
  editLeft: [130, 420],
  editRight: [200, 460],
  presetLeft: [150, 460],
  presetRight: [200, 460],
};

const widths = new SvelteMap<string, number>();

/** The column widths you dragged to. app.css reads them as `--w-<name>`. */
export const columnsState = {
  get style() {
    return [...widths].map(([name, px]) => `--w-${name}:${px}px`).join(';');
  },
  load(saved: Record<string, number>) {
    widths.clear();
    for (const [name, px] of Object.entries(saved)) if (px) widths.set(name, px);
  },
  resize(name: ColumnName, px: number) {
    const [least, most] = LIMITS[name];
    widths.set(name, Math.round(Math.min(most, Math.max(least, px))));
  },
  reset(name: ColumnName) {
    widths.delete(name);
  },
  keep: () => logged(appState.api.setSetting('widths', Object.fromEntries(widths))),
};
