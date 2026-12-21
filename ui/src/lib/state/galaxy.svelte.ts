/** Which galaxy is open: made up of example stars, or of the open folder's files. */
class GalaxyState {
  open = $state<'demo' | 'folder' | null>(null);
}

export const galaxy = new GalaxyState();
