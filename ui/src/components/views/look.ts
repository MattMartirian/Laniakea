/**
 * How cards are drawn and spaced in the masonry and cards views. Layouts pick
 * one so the same views can feel roomy, dense or like a bare image wall.
 */
export type CardVariant = 'standard' | 'compact' | 'bare' | 'flush';

export interface CardLook {
  variant: CardVariant;
  /** Height of the text under the preview; 0 for none. */
  footer: number;
  minColumn: number;
  gap: number;
  pad: number;
}

export const LOOKS: Record<CardVariant, CardLook> = {
  standard: { variant: 'standard', footer: 72, minColumn: 220, gap: 16, pad: 16 },
  compact: { variant: 'compact', footer: 52, minColumn: 230, gap: 12, pad: 12 },
  bare: { variant: 'bare', footer: 0, minColumn: 200, gap: 6, pad: 6 },
  /** Big previews with a one-line caption and no frame, sitting on the page. */
  flush: { variant: 'flush', footer: 40, minColumn: 250, gap: 14, pad: 4 },
};
