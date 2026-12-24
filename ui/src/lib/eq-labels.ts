import { MAX_HZ, MIN_HZ, type BandType } from './eq';

export { MAX_HZ, MIN_HZ };

/** The words for a band type, through the translator, so the list in the panel stays in one place. */
export function formatBandType(type: BandType, t: (key: string) => string): string {
  return t(`eq.type.${type}`);
}
