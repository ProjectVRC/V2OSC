import type { PagePath } from '#lib/constants/pages.js';
import { logged } from '#lib/utils/error.js';
import { goto } from '$app/navigation';
import { resolve } from '$app/paths';
import { page } from '$app/state';
import { appState } from './app-state.svelte.js';
import { editorState } from './editor-state.svelte.js';
import { libraryState } from './library-state.svelte.js';

export type EditorPath = '/toggles' | '/presets';

const EDITORS: readonly string[] = ['/toggles', '/presets'];
export const isEditor = (path: string): path is EditorPath => EDITORS.includes(path);

let turn = 0;

/**
 * Pages replace each other in the history, so the mouse's back button can't skip the questions
 * asked here. Focus stays on the button you pressed, and +layout.svelte does the scrolling.
 */
async function go(path: PagePath, mine: number) {
  try {
    await goto(resolve(path), { replace: true, reset: false });
  } catch (error) {
    if (mine === turn) throw error; // otherwise a newer click took over
  }
}

/** Opens an avatar in Edit toggles or Presets. False when you kept the one you were editing. */
export async function openEditor(id: string, target: EditorPath): Promise<boolean> {
  const mine = ++turn;
  if (!(await editorState.open(id)) || mine !== turn) return false;
  await go(target, mine);
  return true;
}

/** A click in the sidebar. A newer click cancels anything still loading. */
export async function openPage(path: PagePath) {
  const mine = ++turn;
  editorState.cancelOpening();
  if (path === '/avatars') {
    await libraryState.load();
    if (mine !== turn) return;
    void logged(libraryState.readVrcxd());
  }
  if (isEditor(path)) {
    // Moving between Edit and Presets keeps the avatar you picked. Coming from elsewhere with
    // nothing unsaved, they open the one you're wearing.
    const staying = isEditor(page.url.pathname) && editorState.editing;
    const worn = appState.snapshot?.avatar;
    if (!staying && !editorState.dirty && worn) {
      await openEditor(worn.id, path);
      return;
    }
  }
  await go(path, mine);
}
