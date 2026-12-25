<script lang="ts">
  /**
   * "Build your own theme": a name, every colour the app uses, one picker for the colour chosen, and a preview of the
   * app in those colours. Applying keeps it as a theme of its own in the list (a new one each time, or the one being
   * edited). With "change the whole app" on, each colour is also shown on the real app as it is picked (and goes back
   * on cancel); off, only the preview changes until the colours are applied.
   */
  import ColorPicker from './ColorPicker.svelte';
  import Icon from './Icon.svelte';
  import Select from './Select.svelte';
  import Switch from './Switch.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { CUSTOM_GROUPS, type CustomColors, baseColors, contrast, inlineStyle } from '../lib/custom-theme';
  import { userThemes } from '../lib/state/user-themes.svelte';
  import { settings } from '../lib/state/settings.svelte';
  import { colorsOfTheme } from '../lib/theme-colors';
  import { allThemes, applyTheme, schemeOf, type Scheme } from '../lib/themes';
  import { i18n } from '../lib/i18n/index.svelte';

  type VarName = keyof CustomColors;

  let dialog = $state<HTMLDialogElement>();
  let draft = $state<CustomColors>(baseColors('dark'));
  let scheme = $state<Scheme>('dark');
  let name = $state('');
  let selected = $state<VarName>('accent');
  let applied = false;
  /** The id of the theme being edited; null for a new one. */
  let editing: string | null = null;

  /** The colour each text-like colour is read on, to show whether it reads well. */
  const READ_ON: Partial<Record<VarName, VarName>> = {
    text: 'surface-1', 'text-2': 'surface-1', 'text-3': 'surface-1',
    accent: 'surface-1', 'accent-text': 'accent', focus: 'surface-1',
    danger: 'surface-1', warning: 'surface-1', success: 'surface-1',
    'kind-image-text': 'surface-2', 'kind-video-text': 'surface-2', 'kind-audio-text': 'surface-2',
    'kind-link-text': 'surface-2', 'kind-note-text': 'surface-2',
    'amber-text': 'amber',
  };

  // The dialog opens and closes with the state, so any panel can ask for it.
  $effect(() => {
    const request = userThemes.builder;
    if (request && !dialog?.open) {
      const mine = request.id ? userThemes.find(request.id) : undefined;
      draft = mine ? { ...mine.colors } : baseColors('dark');
      scheme = mine?.scheme ?? 'dark';
      name = mine?.name ?? t('themeBuilder.defaultName', { n: userThemes.list.length + 1 });
      editing = mine?.id ?? null;
      applied = false;
      base = mine ? '' : 'dark';
      if (userThemes.live) userThemes.showDraft(draft, scheme);
      dialog?.showModal();
    } else if (!request && dialog?.open) dialog.close();
  });

  function onClose(): void {
    // Whatever was shown on the app and not applied goes back to the theme that was on.
    userThemes.clearDraft();
    applyTheme(settings.theme);
    userThemes.builder = undefined;
  }

  function change(name: VarName, hex: string): void {
    draft[name] = hex;
    if (userThemes.live) userThemes.showDraft(draft, scheme);
  }

  function setScheme(next: Scheme): void {
    scheme = next;
    if (userThemes.live) userThemes.showDraft(draft, scheme);
  }

  /** The theme the colours were copied from, shown in the list; it is only read, never changed. */
  let base = $state('');
  const bases = $derived(allThemes().filter((x) => x.id !== editing).map((x) => ({ value: x.id, label: x.name[i18n.locale] })));

  /** Copies another theme's colours and scheme into the draft. */
  function startFrom(id: string): void {
    base = id;
    draft = colorsOfTheme(id);
    setScheme(schemeOf(id));
  }

  function setLive(on: boolean): void {
    userThemes.setLive(on);
    if (on) userThemes.showDraft(draft, scheme);
    else {
      userThemes.clearDraft();
      applyTheme(settings.theme);
    }
  }

  function apply(): void {
    const id = editing ?? userThemes.add(name, scheme, draft);
    if (editing) userThemes.update(editing, name, scheme, draft);
    applied = true;
    // Back to the theme that was on, then on to this one, so the page fades into it.
    userThemes.clearDraft();
    applyTheme(settings.theme);
    settings.setTheme(id);
    dialog?.close();
  }

  const preview = $derived(inlineStyle(draft, scheme));
  const ratio = (name: VarName): string | null => {
    const against = READ_ON[name];
    return against ? contrast(draft[name], draft[against]).toFixed(1) : null;
  };
</script>

<dialog bind:this={dialog} class="dialog" aria-labelledby="theme-builder-title" onclose={onClose}>
  <header>
    <h2 id="theme-builder-title" class="visually-hidden">{t('themeBuilder.title')}</h2>
    <label class="namefield">
      <span class="visually-hidden">{t('themeBuilder.name')}</span>
      <input type="text" maxlength="40" autocomplete="off" spellcheck="false" placeholder={t('themeBuilder.name')} bind:value={name} />
      <Icon name="edit" size={16} />
    </label>
    <button class="btn icon ghost" type="button" aria-label={t('themeBuilder.close')} onclick={() => dialog?.close()}>
      <Icon name="close" size={16} />
    </button>
  </header>

  <div class="options">
    <Switch flat label={t('themeBuilder.live')} hint={t('themeBuilder.live.hint')} checked={userThemes.live} onchange={setLive} />
    <div class="scheme">
      <span class="scheme-label" id="theme-builder-scheme">{t('themeBuilder.scheme')}</span>
      <div class="chips" role="radiogroup" aria-labelledby="theme-builder-scheme">
        {#each ['dark', 'light'] as const as option (option)}
          <button class={['chip', { on: scheme === option }]} type="button" role="radio" aria-checked={scheme === option} onclick={() => setScheme(option)}>
            {t(`settings.scheme.${option}`)}
          </button>
        {/each}
      </div>
      <span class="scheme-label">{t('themeBuilder.base')}</span>
      <div class="base">
        <Select label={t('themeBuilder.base')} value={base} options={bases} placeholder={t('themeBuilder.basePlaceholder')} onchange={startFrom} />
      </div>
    </div>
  </div>

  <div class="body">
    <div class="list" role="listbox" aria-label={t('themeBuilder.colors')}>
      {#each CUSTOM_GROUPS as group (group.id)}
        <h3>{t(`themeBuilder.group.${group.id}`)}</h3>
        {#each group.vars as name (name)}
          {const low = $derived(ratio(name) !== null && Number(ratio(name)) < (name === 'focus' ? 3 : 4.5))}
          <button class={['row', { on: selected === name }]} type="button" role="option" aria-selected={selected === name} onclick={() => (selected = name)}>
            <span class="chipcolor" style:background={draft[name]}></span>
            <span class="name">{t(`themeBuilder.var.${name}`)}</span>
            {#if ratio(name)}
              <span class={['ratio', { low }]} title={t('themeBuilder.contrast', { name: t(`themeBuilder.var.${READ_ON[name]}`), ratio: ratio(name) ?? '' })}>{ratio(name)}</span>
            {/if}
            <span class="hex">{draft[name]}</span>
          </button>
        {/each}
      {/each}
    </div>

    <div class="side">
      <section class="pick" aria-label={t('themeBuilder.picker', { name: t(`themeBuilder.var.${selected}`) })}>
        <h3>{t(`themeBuilder.var.${selected}`)}</h3>
        <ColorPicker value={draft[selected]} onchange={(hex) => change(selected, hex)} />
      </section>

      <section class="preview-wrap">
        <h3>{t('themeBuilder.preview')}</h3>
        <div class="preview" style={preview}>
          <div class="pv-side">
            <span class="pv-item on">{t('themeBuilder.pv.library')}</span>
            <span class="pv-item">{t('themeBuilder.pv.tags')}</span>
          </div>
          <div class="pv-main">
            <div class="pv-bar">
              <span class="pv-field">{t('themeBuilder.pv.search')}</span>
              <span class="pv-btn">{t('themeBuilder.pv.open')}</span>
            </div>
            <div class="pv-card">
              <strong>{t('themeBuilder.pv.title')}</strong>
              <span class="pv-2">{t('themeBuilder.pv.detail')}</span>
              <span class="pv-3">{t('themeBuilder.pv.faint')}</span>
            </div>
            <div class="pv-kinds">
              {#each ['image', 'video', 'audio', 'link', 'note'] as kind (kind)}
                <span class="pv-kind" style:--k="var(--kind-{kind})" style:color="var(--kind-{kind}-text)">{kind[0].toUpperCase()}</span>
              {/each}
            </div>
            <div class="pv-status">
              <span style:color="var(--danger)">{t('themeBuilder.pv.error')}</span>
              <span style:color="var(--warning)">{t('themeBuilder.pv.warn')}</span>
              <span style:color="var(--success)">{t('themeBuilder.pv.ok')}</span>
              <span class="pv-focus">{t('themeBuilder.pv.focus')}</span>
            </div>
            <div class="pv-shelf">
              <span class="pv-amber">{t('themeBuilder.pv.shelf')}</span>
              <span class="pv-amber-focus"></span>
            </div>
          </div>
        </div>
      </section>
    </div>
  </div>

  <footer>
    <button class="btn" type="button" onclick={() => dialog?.close()}>{t('themeBuilder.cancel')}</button>
    <button class="btn primary" type="button" onclick={apply}>{t('themeBuilder.apply')}</button>
  </footer>
</dialog>

<style>
  .dialog {
    width: min(1040px, calc(100vw - 32px));
    max-height: min(90vh, 760px);
    padding: 16px 18px;
    color: var(--text);
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
  }
  .dialog[open] {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .dialog::backdrop {
    background: rgb(0 0 0 / 0.55);
  }
  header,
  footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  footer {
    justify-content: flex-end;
  }
  .namefield {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 8px;
    color: var(--text-3);
  }
  .namefield input {
    flex: 1;
    min-width: 0;
    border: 0;
    border-bottom: 1px solid var(--border);
    background: none;
    color: var(--text);
    font: inherit;
    font-size: 18px;
    font-weight: 600;
  }
  .namefield input:focus {
    outline: none;
    border-bottom-color: var(--accent);
  }
  h3 {
    margin: 10px 0 4px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--text-3);
  }
  .options {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .scheme {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }
  .base {
    min-width: 200px;
  }
  .chips {
    display: flex;
    gap: 6px;
  }
  .chip {
    padding: 4px 12px;
    border: 1px solid var(--border);
    border-radius: 999px;
    font: inherit;
    font-size: 12px;
    color: inherit;
    background: var(--surface-2);
    cursor: pointer;
  }
  .chip.on {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 20%, var(--surface-2));
  }
  .body {
    display: grid;
    grid-template-columns: minmax(250px, 0.9fr) minmax(0, 1.3fr);
    gap: 16px;
    flex: 1;
    min-height: 0;
  }
  .list,
  .side {
    min-height: 0;
    overflow: auto;
    overscroll-behavior: contain;
  }
  .list {
    padding-right: 6px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 4px 6px;
    border: 1px solid transparent;
    border-radius: var(--radius-s);
    font: inherit;
    font-size: 13px;
    text-align: left;
    color: var(--text);
    background: none;
    cursor: pointer;
  }
  .row:hover {
    background: var(--surface-2);
  }
  .row.on {
    border-color: var(--accent);
    background: var(--surface-2);
  }
  .chipcolor {
    flex: none;
    width: 20px;
    height: 20px;
    border-radius: 5px;
    box-shadow: inset 0 0 0 1px rgb(128 128 128 / 0.5);
  }
  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hex {
    font-family: ui-monospace, 'Cascadia Mono', monospace;
    font-size: 12px;
    color: var(--text-3);
  }
  .ratio {
    padding: 0 6px;
    border-radius: 999px;
    font-size: 11px;
    color: var(--success);
    box-shadow: inset 0 0 0 1px currentColor;
  }
  .ratio.low {
    color: var(--danger);
  }
  .pick :global(.color-picker) {
    max-width: 440px;
  }
  /* The preview wears the draft colours by its own inline variables. */
  .preview {
    display: grid;
    grid-template-columns: 90px minmax(0, 1fr);
    min-height: 210px;
    overflow: hidden;
    color: var(--text);
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    font-size: 12px;
  }
  .pv-side {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px;
    background: var(--surface-1);
    border-right: 1px solid var(--border);
  }
  .pv-item {
    padding: 3px 6px;
    border-radius: var(--radius-s);
    color: var(--text-2);
  }
  .pv-item.on {
    color: var(--accent-text);
    background: var(--accent);
  }
  .pv-main {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px;
  }
  .pv-bar {
    display: flex;
    gap: 6px;
  }
  .pv-field {
    flex: 1;
    padding: 3px 8px;
    color: var(--text-3);
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
  }
  .pv-btn {
    padding: 3px 10px;
    color: var(--accent-text);
    background: var(--accent-strong);
    border-radius: var(--radius-s);
  }
  .pv-card {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px;
    background: var(--surface-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
  }
  .pv-2 {
    color: var(--text-2);
  }
  .pv-3 {
    color: var(--text-3);
  }
  .pv-kinds,
  .pv-status {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .pv-kind {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    font-weight: 700;
    border-radius: var(--radius-s);
    background: color-mix(in srgb, var(--k) 24%, var(--surface-2));
  }
  .pv-focus {
    padding: 1px 6px;
    outline: 2px solid var(--focus);
    outline-offset: 1px;
    border-radius: var(--radius-s);
  }
  .pv-shelf {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 6px;
    border-radius: var(--radius-s);
    background: linear-gradient(to right, var(--surface-1), color-mix(in srgb, var(--pole) 30%, var(--surface-1)));
  }
  .pv-amber {
    padding: 3px 10px;
    color: var(--amber-text);
    background: var(--amber);
    border-bottom: 2px solid var(--amber-strong);
    border-radius: var(--radius-s);
  }
  .pv-amber-focus {
    width: 18px;
    height: 18px;
    border: 2px solid var(--amber-focus);
    border-radius: 50%;
  }
  @media (max-width: 760px) {
    .body {
      grid-template-columns: 1fr;
    }
  }
</style>
