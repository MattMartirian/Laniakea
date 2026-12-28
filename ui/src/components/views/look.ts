/** How cards are drawn and spaced in the masonry and cards views: big previews with a one-line caption and no frame. */
export interface CardLook {
  /** Height of the text under the preview. */
  footer: number;
  minColumn: number;
  gap: number;
  pad: number;
}

export const LOOK: CardLook = { footer: 40, minColumn: 250, gap: 14, pad: 4 };
