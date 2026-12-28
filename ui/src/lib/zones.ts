/** How protected something is, wherever it is shown. A folder with a password of its own can be in Public, encrypted. */
import type { FolderNode, ZoneKind, ZoneRef } from './api/types';

/**
 * The zone whose rules apply to a file or a folder: Private's when it is in Public but encrypted. Anything that asks
 * "may this leave a trace outside?" asks this, and not for the zone it is shown in.
 */
export function guardOf(what: { zone: ZoneKind; sealed: boolean }): ZoneKind {
  return what.sealed && what.zone === 'public' ? 'private' : what.zone;
}

/** Whether what is listed in these folders, and under them, can include something protected that is open. */
export function holdsProtected(folders: FolderNode[]): boolean {
  return folders.some((f) => !f.locked && (guardOf(f) !== 'public' || f.openFiles === true || holdsProtected(f.children)));
}

const VISIBILITY: Record<ZoneKind, number> = { hidden: 1, private: 2, public: 3 };

/** How much a zone shows: Public everywhere, Hidden only once open, a folder with its own password only by itself. */
export function visibility(zone: ZoneRef): number {
  return zone in VISIBILITY ? VISIBILITY[zone as ZoneKind] : 0;
}

/** The folder a zone is, when it is a folder with a password of its own. */
export function vaultId(zone: ZoneRef): string | null {
  return zone.startsWith('vault:') ? zone.slice('vault:'.length) : null;
}
