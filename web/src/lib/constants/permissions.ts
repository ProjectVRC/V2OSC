/** What V2OSC may touch outside its own folder. Shown when it opens and on the Permissions page. */
export const PERMISSIONS = [
  {
    key: 'fix_files',
    name: 'Fix colour-coded menus',
    note: "Edits VRChat's avatar OSC files so toggles on colour-coded menus respond. The originals are kept.",
  },
  {
    key: 'use_vrcx',
    name: 'Use VRCX for pictures and upload dates',
    note: "Reads VRCX's database (your VRCX data isn't changed) and downloads avatar pictures from VRChat.",
  },
] as const;
