import type { Attachment } from 'svelte/attachments';

/** Runs once, when the element first scrolls into view. */
export const whenSeen =
  (onseen: () => void): Attachment =>
  (element) => {
    const watcher = new IntersectionObserver((entries) => {
      if (!entries.some((entry) => entry.isIntersecting)) return;
      watcher.disconnect();
      onseen();
    });
    watcher.observe(element);
    return () => watcher.disconnect();
  };
