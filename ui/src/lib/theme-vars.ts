/** The colour variables a theme fade blends. A new colour token must be listed here or it will snap (the test checks). */
/** Every colour variable a theme sets. The rest of a theme (colour-scheme) cannot be blended and switches at once. */
export const THEME_VARS = [
  'bg', 'surface-1', 'surface-2', 'surface-3', 'border', 'text', 'text-2', 'text-3',
  'accent', 'accent-strong', 'accent-text', 'danger', 'warning', 'success', 'focus',
  'kind-image', 'kind-image-text', 'kind-video', 'kind-video-text', 'kind-audio', 'kind-audio-text',
  'kind-link', 'kind-link-text', 'kind-note', 'kind-note-text',
  'amber', 'amber-strong', 'amber-text', 'amber-focus', 'pole',
] as const;
