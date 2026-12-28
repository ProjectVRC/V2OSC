/** The message of whatever was thrown. Tauri commands reject with plain text. */
export const messageOf = (error: unknown): string =>
  error instanceof Error ? error.message : String(error);

/** For work nobody waits for. The program itself says what went wrong, beside the command box. */
export const logged = <T>(work: Promise<T>): Promise<T | void> => work.catch(console.error);
