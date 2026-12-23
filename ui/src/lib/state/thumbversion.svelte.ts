/**
 * A thumbnail the user (or the first-frame maker) has just replaced. The address of a thumbnail never changes
 * on its own and the browser keeps it for a week, so a counter per item is added to the address to make it
 * look new.
 */
export const thumbVersions = $state<Record<string, number>>({});

export function bumpThumb(id: string): void {
  thumbVersions[id] = (thumbVersions[id] ?? 0) + 1;
}
