/**
 * The full-screen viewer for layouts that do not place their own: the index
 * of the open item among the listed items, or null when closed.
 */
class ViewerState {
  index = $state<number | null>(null);
}

export const viewer = new ViewerState();
