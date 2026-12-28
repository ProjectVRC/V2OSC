export type SetupPart = 'aliases' | 'controls' | 'presets' | 'menus' | 'renames' | 'layouts';
export type MergeMode = 'keep' | 'replace';

/** What an import would add and where it differs from yours. */
export interface SetupSummary {
  avatars: number;
  added: number;
  conflicts: number;
  changed: number;
  /** Left out because V2OSC's own commands use those words. */
  reserved: number;
  /** Left out because they would change what your own phrases do. */
  clashing: number;
  /** Left out because the Automatic page uses that preset name. */
  automatic: number;
  counts: Record<SetupPart, { added: number; conflicts: number }>;
}
