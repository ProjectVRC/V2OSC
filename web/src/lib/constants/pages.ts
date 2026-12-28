/** The pages in the order of the sidebar. `icon` is the inside of a 24×24 svg. */
export const PAGES = [
  {
    path: '/',
    name: 'Now wearing',
    icon: '<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="2.5"/>',
  },
  {
    path: '/avatars',
    name: 'Avatars',
    icon: '<circle cx="12" cy="8" r="4"/><path d="M4 20c1-4 4.5-6 8-6s7 2 8 6"/>',
  },
  {
    path: '/toggles',
    name: 'Edit toggles',
    icon: '<path d="M4 20l1-4L16 5l3 3L8 19z"/>',
  },
  {
    path: '/presets',
    name: 'Presets',
    icon: '<path d="M12 4l2.4 5 5.6.8-4 3.9 1 5.5-5-2.7-5 2.7 1-5.5-4-3.9 5.6-.8z"/>',
  },
  {
    path: '/vrchat',
    name: 'VRChat',
    icon: '<rect x="3" y="7" width="18" height="12" rx="3"/><circle cx="12" cy="13" r="3.5"/><path d="M8 7l1.5-3h5L16 7"/>',
  },
  { path: '/chatbox', name: 'Chatbox', icon: '<path d="M4 5h16v11H10l-5 4v-4H4z"/>' },
  { path: '/automatic', name: 'Automatic', icon: '<path d="M13 3L5 14h6l-1 7 8-11h-6z"/>' },
  {
    path: '/audio',
    name: 'Audio',
    icon: '<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5 11a7 7 0 0014 0M12 18v3"/>',
  },
  {
    path: '/themes',
    name: 'Themes',
    icon: '<circle cx="12" cy="12" r="8"/><path d="M12 4a8 8 0 010 16z" fill="currentColor"/>',
  },
  { path: '/activity', name: 'Activity', icon: '<path d="M5 7h14M5 12h14M5 17h9"/>' },
  {
    path: '/permissions',
    name: 'Permissions',
    icon: '<path d="M12 3l8 3v5c0 5-3.5 8.5-8 10-4.5-1.5-8-5-8-10V6z"/>',
  },
] as const;

export type PagePath = (typeof PAGES)[number]['path'];
