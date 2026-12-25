<script lang="ts">
  /**
   * Edit one tag: its name and its colour. The colour can be picked on the square, typed as hex,
   * set with the RGB sliders or typed as HSV, and the preview shows the tag as it will look.
   */
  import Icon from './Icon.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import ColorPicker from './ColorPicker.svelte';
  import { tint, parseHex, toHex } from '../lib/color';

  let {
    name,
    color,
    onSave,
    onClose,
  }: {
    name: string;
    color: string | null;
    onSave: (name: string, color: string | null) => void | Promise<void>;
    onClose: () => void;
  } = $props();

  let dialog = $state<HTMLDialogElement>();
  let draft = $state('');
  let hasColor = $state(false);
  let saving = $state(false);
  /** The colour being edited; it counts only once the user has chosen one (`hasColor`). */
  let hex = $state('#8f9dff');
  const shown = $derived(hasColor ? hex : null);
  const normalized = $derived(draft.trim().toLowerCase().replace(/\s+/g, '_'));

  export function open(): void {
    draft = name;
    const parsed = color ? parseHex(color) : null;
    hasColor = parsed !== null;
    if (parsed) hex = toHex(parsed);
    dialog?.showModal();
  }

  function choose(next: string): void {
    hex = next;
    hasColor = true;
  }

  async function save(): Promise<void> {
    if (normalized === '' || saving) return;
    saving = true;
    try {
      await onSave(normalized, shown);
      dialog?.close();
    } finally {
      saving = false;
    }
  }
</script>

<dialog bind:this={dialog} class="dialog" aria-labelledby="tag-edit-title" onclose={onClose}>
  <div class="grid">
    <section class="left">
      <h2 id="tag-edit-title" class="visually-hidden">{t('tags.edit.title')}</h2>
      <label class="name">
        <span class="visually-hidden">{t('tags.edit.name')}</span>
        <input type="text" maxlength="64" autocomplete="off" spellcheck="false" bind:value={draft} />
        <Icon name="edit" size={16} />
      </label>

      <ColorPicker value={hex} onchange={choose} />
    </section>

    <section class="right">
      <button class="btn icon ghost close" type="button" aria-label={t('tags.manager.close')} onclick={() => dialog?.close()}>
        <Icon name="close" size={16} />
      </button>
      <div class="preview">
        <p class="label">{t('tags.edit.preview')}</p>
        <span class="pill" style={tint(shown)}>
          <span>{normalized === '' ? '…' : normalized}</span>
        </span>
        <button class="btn ghost" type="button" disabled={!hasColor} onclick={() => (hasColor = false)}>
          {t('tags.edit.noColor')}
        </button>
      </div>
      <div class="actions">
        <button class="btn" type="button" onclick={() => dialog?.close()}>{t('tags.manager.cancel')}</button>
        <button class="btn primary" type="button" disabled={normalized === '' || saving} onclick={save}>
          {t('tags.edit.save')}
        </button>
      </div>
    </section>
  </div>
</dialog>

<style>
  .dialog {
    width: min(720px, calc(100vw - 32px));
    padding: 0;
    color: var(--text);
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
  }
  .dialog::backdrop {
    background: rgb(0 0 0 / 0.55);
  }
  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1.25fr) minmax(0, 1fr);
  }
  .left {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 18px;
    border-right: 1px solid var(--border);
  }
  .name {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--border);
    color: var(--text-3);
  }
  .name input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    color: var(--text);
    font: inherit;
    font-size: 18px;
    font-weight: 600;
  }
  .name input:focus {
    outline: none;
  }
  .right {
    position: relative;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    padding: 18px;
    min-height: 320px;
  }
  .close {
    align-self: flex-end;
  }
  .preview {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
  }
  .label {
    margin: 0;
    font-size: 12px;
    color: var(--text-3);
  }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 7px 16px;
    font-size: 16px;
    border: 1px dashed var(--border);
    border-radius: 999px;
    background: var(--surface-2);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  @media (max-width: 620px) {
    .grid {
      grid-template-columns: 1fr;
    }
    .left {
      border-right: 0;
      border-bottom: 1px solid var(--border);
    }
  }
</style>
