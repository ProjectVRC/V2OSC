/**
 * Puts the dragged things into the places they held between them, so a list that shows only
 * some of `all` can be sorted without moving the rest. False if nothing moved.
 */
export function rearrange<T>(all: T[], wanted: T[]): boolean {
  const places = wanted.map((item) => all.indexOf(item)).sort((a, b) => a - b);
  if (wanted.every((item, i) => all[places[i]] === item)) return false;
  places.forEach((at, i) => {
    all[at] = wanted[i];
  });
  return true;
}
