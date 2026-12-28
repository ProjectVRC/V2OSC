import type { Attachment } from 'svelte/attachments';

interface SortableOptions<T> {
  item: T;
  /** False leaves the row where it is, e.g. for a removed toggle. */
  enabled?: boolean;
  /** Gets the items of all sortable rows with the same parent, top to bottom. */
  onsort: (order: T[]) => void;
}

const items = new WeakMap<Element, unknown>();

/**
 * Lets a row be dragged into another place among the sortable rows next to it. The rows move in
 * the page while you drag, and are put back before `onsort` runs, so Svelte finds them where it
 * left them and moves them itself.
 */
export function sortable<T>({
  item,
  enabled = true,
  onsort,
}: SortableOptions<T>): Attachment<HTMLElement> {
  return (row) => {
    if (!enabled) return;
    row.classList.add('sortable');
    items.set(row, item);
    let stopDrag: ((dropped: boolean) => void) | undefined;
    let moving = false;
    // Svelte writes the whole class attribute when a row is selected, which drops ours.
    const classes = new MutationObserver(() => {
      for (const name of moving ? ['sortable', 'moving'] : ['sortable']) {
        if (!row.classList.contains(name)) row.classList.add(name);
      }
    });
    classes.observe(row, { attributeFilter: ['class'] });

    const start = (down: PointerEvent) => {
      const inner = (down.target as Element).closest('button, input');
      const parent = row.parentElement;
      if (down.button || !parent || (inner && inner !== row)) return;
      const pane = row.closest('.pane');
      const home = row.nextSibling;
      const rows = () => [...parent.children].filter((e) => items.has(e));
      let y = down.clientY;
      let timer: ReturnType<typeof setInterval> | undefined;

      const place = () => {
        const others = rows().filter((e) => e !== row);
        const next = others.find((e) => {
          const box = e.getBoundingClientRect();
          return y < box.top + box.height / 2;
        });
        if (next) {
          if (row.nextElementSibling !== next) next.before(row);
        } else if (others.length && others.at(-1)!.nextElementSibling !== row) {
          others.at(-1)!.after(row);
        }
      };
      // Holding near the top or bottom of the list scrolls it.
      const scroll = () => {
        if (!pane) return;
        const box = pane.getBoundingClientRect();
        const by = y < box.top + 36 ? -9 : y > box.bottom - 36 ? 9 : 0;
        if (by) {
          pane.scrollTop += by;
          place();
        }
      };
      const move = (event: PointerEvent) => {
        if (event.pointerId !== down.pointerId) return;
        // Let go somewhere we didn't hear about.
        if (!(event.buttons & 1)) return finish(false);
        y = event.clientY;
        if (!moving) {
          if (Math.abs(y - down.clientY) < 6) return;
          moving = true;
          row.classList.add('moving');
          document.body.classList.add('sorting');
          timer = setInterval(scroll, 30);
        }
        place();
      };
      const up = (event: PointerEvent) => {
        if (event.pointerId === down.pointerId) finish(event.type === 'pointerup');
      };
      const lost = () => finish(false);
      const finish = (dropped: boolean) => {
        stopDrag = undefined;
        window.removeEventListener('pointermove', move);
        window.removeEventListener('pointerup', up);
        window.removeEventListener('pointercancel', up);
        window.removeEventListener('blur', lost);
        clearInterval(timer);
        if (!moving) return; // an ordinary click
        moving = false;
        row.classList.remove('moving');
        document.body.classList.remove('sorting');
        if (dropped) {
          // Letting go mustn't also count as a click on whatever is underneath.
          const swallow = (click: Event) => {
            click.stopPropagation();
            click.preventDefault();
          };
          window.addEventListener('click', swallow, true);
          setTimeout(() => window.removeEventListener('click', swallow, true));
        }
        if (!row.isConnected) return;
        const order = rows().map((e) => items.get(e) as T);
        parent.insertBefore(row, home?.parentNode === parent ? home : null);
        if (dropped) onsort(order);
      };
      stopDrag = finish;
      window.addEventListener('pointermove', move);
      window.addEventListener('pointerup', up);
      window.addEventListener('pointercancel', up);
      window.addEventListener('blur', lost);
    };

    row.addEventListener('pointerdown', start);
    return () => {
      stopDrag?.(false);
      classes.disconnect();
      row.removeEventListener('pointerdown', start);
      row.classList.remove('sortable');
      items.delete(row);
    };
  };
}
