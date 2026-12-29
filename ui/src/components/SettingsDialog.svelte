<script lang="ts">
  import { i18n, LOCALES, t, type Locale } from '../lib/i18n/index.svelte';
  import Select from './Select.svelte';
  import { motion, type MotionPreference } from '../lib/motion/index.svelte';
  import { COMMON_EXTENSIONS } from '../lib/extensions';
  import {
    CRISP_CHOICES,
    IMMERSIVE_HIDE_CHOICES,
    MAX_AUTO_LOCK,
    ORPHAN_POLICIES,
    PAGE_MAX,
    PAGE_MIN,
    PAGE_PRESETS,
    PAGED_MODES,
    settings,
    type PagedMode,
  } from '../lib/state/settings.svelte';
  import { allThemes } from '../lib/themes';
  import { userThemes } from '../lib/state/user-themes.svelte';
  import type { ProtectedSettings, ZoneKind } from '../lib/api/types';
  import { library } from '../lib/state/library.svelte';
  import { deletePolicy } from '../lib/state/deletepolicy.svelte';
  import { tagSync } from '../lib/state/tagsync.svelte';
  import { api, isLive } from '../lib/api';
  import BackupSettings from './BackupSettings.svelte';
  import LibrarySettings from './LibrarySettings.svelte';
  import PasswordSettings from './PasswordSettings.svelte';
  import MenuSettings from './MenuSettings.svelte';
  import ShortcutSettings from './ShortcutSettings.svelte';
  import { thumbLog } from '../lib/state/thumblog.svelte';
  import { toasts } from '../lib/state/toasts.svelte';
  import { saveRepeatAll, savedRepeatAll } from '../lib/video-controls.svelte';
  import Icon from './Icon.svelte';
  import Switch from './Switch.svelte';
  import Reveal from './Reveal.svelte';
  import { mRise } from '../lib/motion/transitions';

  /** Videos and GIFs start over by themselves; the viewer's menu keeps the same choice. */
  let repeatMedia = $state(savedRepeatAll());
  /** Views whose page size is being typed by hand, so the number box stays while it holds a preset's value. */
  let typedBy = $state<PagedMode[]>([]);

  let { onUnlockAll }: { onUnlockAll: () => void } = $props();

  let dialog = $state<HTMLDialogElement>();

  type Category = 'general' | 'themes' | 'behavior' | 'shortcuts' | 'library' | 'backup' | 'security' | 'menus';
  const CATEGORIES = $derived<Category[]>(
    isLive
      ? ['general', 'themes', 'behavior', 'shortcuts', 'library', 'backup', 'security', 'menus']
      : ['general', 'themes', 'behavior', 'shortcuts', 'security', 'menus'],
  );
  let category = $state<Category>('general');

  /** Arrow keys move through the categories, like tabs. */
  function onTabKey(event: KeyboardEvent): void {
    const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
    if (!step && event.key !== 'Home' && event.key !== 'End') return;
    event.preventDefault();
    const at = CATEGORIES.indexOf(category);
    const next =
      event.key === 'Home' ? 0 : event.key === 'End' ? CATEGORIES.length - 1 : (at + step + CATEGORIES.length) % CATEGORIES.length;
    category = CATEGORIES[next];
    document.getElementById(`settings-tab-${category}`)?.focus();
  }

  export function open(): void {
    dialog?.showModal();
  }

  /** How protected zones open and lock. `null` until the service has answered. */
  let protection = $state<ProtectedSettings | null>(null);
  $effect(() => {
    if (category === 'security' && protection === null) void api.protectedSettings().then((now) => (protection = now));
  });

  async function protect(change: Partial<ProtectedSettings>): Promise<void> {
    if (protection) Object.assign(protection, change);
    await api.setProtectedSettings(change);
  }

  const MOTION: MotionPreference[] = ['system', 'full', 'reduced', 'none'];
  const FOREVER_ZONES: ZoneKind[] = ['public', 'private', 'hidden'];

  $effect(() => {
    if (category === 'behavior') {
      void deletePolicy.load();
      void tagSync.load().catch(() => undefined);
    }
  });

  /** The theme whose delete button was pressed once; a second press deletes it. */
  let confirmDelete = $state<string | null>(null);
  function removeTheme(id: string): void {
    if (confirmDelete !== id) {
      confirmDelete = id;
      return;
    }
    confirmDelete = null;
    userThemes.remove(id);
    if (settings.theme === id) settings.setTheme('dark');
  }

  type SchemeFilter = 'all' | 'light' | 'dark';
  const SCHEME_FILTERS: SchemeFilter[] = ['all', 'light', 'dark'];
  let schemeFilter = $state<SchemeFilter>('all');

  /** Favourites first, in the order they were marked, then the rest as listed; narrowed by the filter. */
  const shownThemes = $derived.by(() => {
    const favorites = settings.favoriteThemes;
    const every = allThemes();
    const fav = favorites.flatMap((id) => every.filter((th) => th.id === id));
    const rest = every.filter((th) => !favorites.includes(th.id));
    return [...fav, ...rest].filter((th) => schemeFilter === 'all' || th.scheme === schemeFilter);
  });
</script>

<dialog bind:this={dialog} class="dialog" aria-labelledby="settings-title">
  <div class="shell">
    <nav class="cats" aria-label={t('settings.title')}>
      <h2 id="settings-title">{t('settings.title')}</h2>
      <div role="tablist" aria-orientation="vertical" tabindex="-1" onkeydown={onTabKey}>
        {#each CATEGORIES as id (id)}
          <button
            id={`settings-tab-${id}`}
            class={['cat', { on: category === id }]}
            type="button"
            role="tab"
            aria-selected={category === id}
            aria-controls="settings-panel"
            tabindex={category === id ? 0 : -1}
            onclick={() => (category = id)}
          >
            {t(`settings.cat.${id}`)}
          </button>
        {/each}
      </div>
    </nav>

    <div class="main">
      <div
        id="settings-panel"
        class={['pane', { single: category === 'library' || category === 'menus' }]}
        role="tabpanel"
        aria-labelledby={`settings-tab-${category}`}
      >
        {#key category}
        <div class="page" in:mRise={{ kind: 'view', distance: 10 }}>
        <h3 class="pane-title">{t(`settings.cat.${category}`)}</h3>

        {#if category === 'general'}
          <div class="field">
            <span>{t('settings.language')}</span>
            <Select
              label={t('settings.language')}
              value={i18n.locale}
              options={LOCALES.map((l) => ({ value: l.id, label: l.label }))}
              onchange={(v) => i18n.set(v as Locale)}
            />
          </div>

          <fieldset class="field">
            <legend>{t('settings.motion')}</legend>
            <div class="choices">
            {#each MOTION as option (option)}
              <label class="radio">
                <input
                  type="radio"
                  name="motion"
                  value={option}
                  checked={motion.preference === option}
                  onchange={() => motion.set(option)}
                />
                {t(`settings.motion.${option}`)}
              </label>
            {/each}
            </div>
          </fieldset>
        {:else if category === 'themes'}
          <p class="hint">{t('settings.themes.hint')}</p>
          <div class="scheme-filter" role="radiogroup" aria-label={t('settings.themes.filter')}>
            {#each SCHEME_FILTERS as option (option)}
              <label class={['chip', { on: schemeFilter === option }]}>
                <input type="radio" name="scheme-filter" value={option} bind:group={schemeFilter} />
                {t(`settings.themes.filter.${option}`)}
              </label>
            {/each}
          </div>
          <div class="themes" role="radiogroup" aria-label={t('settings.cat.themes')}>
            {#each shownThemes as theme (theme.id)}
              {const fav = $derived(settings.favoriteThemes.includes(theme.id))}
              <div class={['theme', { on: settings.theme === theme.id }]}>
              <label class="pick">
                <input
                  type="radio"
                  name="theme"
                  value={theme.id}
                  checked={settings.theme === theme.id}
                  onchange={() => settings.setTheme(theme.id)}
                />
                <span class="swatch" style:background={theme.swatch[0]} aria-hidden="true">
                  <span class="bar" style:background={theme.swatch[1]}></span>
                  <span class="dot" style:background={theme.swatch[2]}></span>
                </span>
                <span class="label">{theme.name[i18n.locale]}</span>
                <span class="desc">{theme.description[i18n.locale]}</span>
                <span class="kind">{t(`settings.scheme.${theme.scheme}`)}</span>
              </label>
              {#if userThemes.find(theme.id)}
                <button type="button" class="mine edit" aria-label={t('themeBuilder.edit', { name: theme.name[i18n.locale] })} title={t('themeBuilder.edit', { name: theme.name[i18n.locale] })} onclick={() => (userThemes.builder = { id: theme.id })}>
                  <Icon name="edit" size={14} />
                </button>
                <button
                  type="button"
                  class={['mine', 'del', { sure: confirmDelete === theme.id }]}
                  aria-label={t(confirmDelete === theme.id ? 'themeBuilder.deleteSure' : 'themeBuilder.delete', { name: theme.name[i18n.locale] })}
                  title={t(confirmDelete === theme.id ? 'themeBuilder.deleteSure' : 'themeBuilder.delete', { name: theme.name[i18n.locale] })}
                  onblur={() => (confirmDelete = null)}
                  onclick={() => removeTheme(theme.id)}
                >
                  <Icon name="trash" size={14} />
                </button>
              {/if}
              <button
                type="button"
                class={['star', { on: fav }]}
                aria-pressed={fav}
                aria-label={t(fav ? 'settings.themes.unfavorite' : 'settings.themes.favorite', { name: theme.name[i18n.locale] })}
                title={t(fav ? 'settings.themes.unfavorite' : 'settings.themes.favorite', { name: theme.name[i18n.locale] })}
                onclick={() => settings.toggleFavoriteTheme(theme.id)}
              >
                <Icon name="star" size={16} />
              </button>
              </div>
            {/each}
            <button type="button" class="theme new" disabled={userThemes.full} onclick={() => (userThemes.builder = { id: null })}>
              <span class="swatch plus" aria-hidden="true"><Icon name="plus" size={34} /></span>
              <span class="newlabel">{t('themeBuilder.new')}</span>
            </button>
          </div>
        {:else if category === 'behavior'}
          <section class="group">
          <h4 class="group-title">{t('settings.group.use')}</h4>
          <p class="group-desc">{t('settings.group.use.hint')}</p>
          <div class="list">
            <Switch flat label={t('settings.openOnClick')} hint={t('settings.openOnClick.hint')} checked={settings.openOnClick} onchange={(on) => settings.setOpenOnClick(on)} />
            <Switch flat label={t('settings.askBeforeDelete')} checked={settings.askBeforeDelete} onchange={(on) => settings.setAskBeforeDelete(on)} />
            <Switch flat label={t('settings.showJobsPopup')} hint={t('settings.showJobsPopup.hint')} checked={settings.showJobsPopup} onchange={(on) => settings.setShowJobsPopup(on)} />
            <Switch
              flat
              label={t('settings.showHiddenZone')}
              hint={t('settings.showHiddenZone.hint')}
              checked={settings.showHiddenZone}
              onchange={(on) => {
                settings.setShowHiddenZone(on);
                void library.refresh();
              }}
            />
          </div>
          </section>
          <section class="group">
          <h4 class="group-title">{t('settings.group.paging')}</h4>
          <p class="group-desc">{t('settings.group.paging.hint')}</p>
          <div class="list">
            {#each PAGED_MODES as mode (mode)}
              {const size = $derived(settings.paging[mode])}
              {const custom = $derived(typedBy.includes(mode) || (size !== 0 && !PAGE_PRESETS.includes(size)))}
              <div class="field paging">
                <span>{t(`view.mode.${mode}`)}</span>
                <div class="paging-controls">
                  {#if custom}
                    <input
                      class="amount"
                      type="number"
                      min={PAGE_MIN}
                      max={PAGE_MAX}
                      step="1"
                      aria-label={t('settings.paging.amount', { view: t(`view.mode.${mode}`), min: PAGE_MIN, max: PAGE_MAX })}
                      value={size}
                      onchange={(e) => {
                        const n = e.currentTarget.valueAsNumber;
                        settings.setPageSize(mode, Number.isFinite(n) ? n : 200);
                        e.currentTarget.value = String(settings.paging[mode]);
                      }}
                    />
                  {/if}
                  <div class="paging-pick">
                    <Select
                      compact
                      label={t('settings.paging.for', { view: t(`view.mode.${mode}`) })}
                      value={custom ? 'custom' : String(size)}
                      options={[
                        { value: '0', label: t('settings.paging.infinite') },
                        ...PAGE_PRESETS.map((n) => ({ value: String(n), label: t('settings.paging.items', { count: n }) })),
                        { value: 'custom', label: t('settings.paging.custom') },
                      ]}
                      onchange={(v) => {
                        if (v === 'custom') {
                          typedBy = [...typedBy, mode];
                          if (size === 0) settings.setPageSize(mode, 200);
                          return;
                        }
                        typedBy = typedBy.filter((m) => m !== mode);
                        settings.setPageSize(mode, Number(v));
                      }}
                    />
                  </div>
                </div>
              </div>
            {/each}
          </div>
          </section>
          <section class="group">
          <h4 class="group-title">{t('settings.group.video')}</h4>
          <p class="group-desc">{t('settings.group.video.hint')}</p>
          <div class="list">
            <fieldset class="field">
              <legend>{t('settings.immersiveHide')}</legend>
              <p class="note">{t('settings.immersiveHide.hint')}</p>
              <div class="choices">
                {#each IMMERSIVE_HIDE_CHOICES as seconds (seconds)}
                  <label class="radio">
                    <input
                      type="radio"
                      name="immersive-hide"
                      value={seconds}
                      checked={settings.immersiveHideSeconds === seconds}
                      onchange={() => settings.setImmersiveHideSeconds(seconds)}
                    />
                    {t('settings.immersiveHide.seconds', { seconds })}
                  </label>
                {/each}
              </div>
            </fieldset>
            <Switch flat label={t('settings.videoAutoplay')} hint={t('settings.videoAutoplay.hint')} checked={settings.videoAutoplay} onchange={(on) => settings.setVideoAutoplay(on)} />
            <Switch flat label={t('settings.audioAutoplay')} hint={t('settings.audioAutoplay.hint')} checked={settings.audioAutoplay} onchange={(on) => settings.setAudioAutoplay(on)} />
            <Switch flat label={t('settings.audioNext')} hint={t('settings.audioNext.hint')} checked={settings.audioNext} onchange={(on) => settings.setAudioNext(on)} />
            <Switch flat label={t('settings.rootOrbit')} hint={t('settings.rootOrbit.hint')} checked={settings.rootOrbit} onchange={(on) => settings.setRootOrbit(on)} />
            <Switch flat label={t('settings.eqUnlimited')} hint={t('settings.eqUnlimited.hint')} checked={settings.eqUnlimited} onchange={(on) => settings.setEqUnlimited(on)} />
            <Switch flat label={t('settings.immersiveZoom')} hint={t('settings.immersiveZoom.hint')} checked={settings.immersiveZoom} onchange={(on) => settings.setImmersiveZoom(on)} />
          </div>
          </section>
          <section class="group">
          <h4 class="group-title">{t('settings.group.images')}</h4>
          <p class="group-desc">{t('settings.group.images.hint')}</p>
          <div class="list">
            <Switch flat label={t('settings.gifAutoplay')} hint={t('settings.gifAutoplay.hint')} checked={settings.gifAutoplay} onchange={(on) => settings.setGifAutoplay(on)} />
            <Switch
              flat
              label={t('settings.repeatMedia')}
              hint={t('settings.repeatMedia.hint')}
              checked={repeatMedia}
              onchange={(on) => {
                repeatMedia = on;
                saveRepeatAll(on);
              }}
            />
            <Switch flat label={t('settings.thumbLog')} hint={t('settings.thumbLog.hint')} checked={thumbLog.on} onchange={(on) => thumbLog.setOn(on)} />
            {#if thumbLog.on}
              <div class="field">
                <button
                  class="btn"
                  type="button"
                  onclick={() => {
                    void navigator.clipboard.writeText(thumbLog.text()).then(() => toasts.show(t('settings.thumbLog.copied', { n: thumbLog.count })));
                  }}
                >
                  {t('settings.thumbLog.copy', { n: thumbLog.count })}
                </button>
                <button class="btn" type="button" onclick={() => thumbLog.clear()}>{t('settings.thumbLog.clear')}</button>
              </div>
            {/if}
            <Switch flat label={t('settings.gifThumbs')} hint={t('settings.gifThumbs.hint')} checked={settings.gifThumbs} onchange={(on) => settings.setGifThumbs(on)} />
            <fieldset class="field">
              <legend>{t('settings.crispBelow')}</legend>
              <p class="note">{t('settings.crispBelow.hint')}</p>
              <div class="choices">
                {#each CRISP_CHOICES as pixels (pixels)}
                  <label class="radio">
                    <input
                      type="radio"
                      name="crisp-below"
                      value={pixels}
                      checked={settings.crispBelow === pixels}
                      onchange={() => settings.setCrispBelow(pixels)}
                    />
                    {pixels === 0 ? t('settings.crispBelow.never') : t('settings.crispBelow.px', { pixels })}
                  </label>
                {/each}
              </div>
            </fieldset>
          </div>
          </section>
          <section class="group">
          <h4 class="group-title">{t('settings.group.extensions')}</h4>
          <p class="group-desc">{t('settings.group.extensions.hint')}</p>
          <div class="list">
            <Switch flat label={t('settings.extAll')} hint={t('settings.extAll.hint')} checked={settings.extensionsAll} onchange={(on) => settings.setExtensionsAll(on)} />
            <Switch
              flat
              label={t('settings.extRare')}
              hint={t('settings.extRare.hint')}
              disabled={settings.extensionsAll}
              checked={settings.extensionsAll || settings.extensionsRare}
              onchange={(on) => settings.setExtensionsRare(on)}
            />
            <details class="more">
              <summary><Icon name="chevron" size={14} />{t('settings.extList')}</summary>
              <div class="more-body">
                {#each COMMON_EXTENSIONS as ext (ext)}
                  <Switch
                    flat
                    label={t('settings.ext.one', { ext })}
                    disabled={settings.extensionsAll}
                    checked={settings.extensionsAll || settings.extensionsOn.includes(ext)}
                    onchange={(on) => settings.setExtension(ext, on)}
                  />
                {/each}
              </div>
            </details>
          </div>
          </section>
          <section class="group">
          <h4 class="group-title">{t('settings.group.advanced')}</h4>
          <p class="group-desc">{t('settings.group.advanced.hint')}</p>
          <div class="list">
            <Switch flat label={t('settings.advanced')} hint={t('settings.advanced.hint')} checked={settings.advancedAvailable} onchange={(on) => settings.setAdvancedAvailable(on)} />
          </div>
          </section>
          <section class="group">
          <h4 class="group-title">{t('settings.group.tags')}</h4>
          <p class="group-desc">{t('settings.group.tags.hint')}</p>
          <fieldset class="field">
            <legend>{t('settings.orphanTags')}</legend>
            <p class="note">{t('settings.orphanTags.hint')}</p>
            <div class="choices">
              {#each ORPHAN_POLICIES as option (option)}
                <label class="radio">
                  <input
                    type="radio"
                    name="orphan-tags"
                    value={option}
                    checked={settings.orphanPolicy === option}
                    onchange={() => settings.setOrphanPolicy(option)}
                  />
                  {t(`settings.orphanTags.${option}`)}
                </label>
              {/each}
            </div>
          </fieldset>
          <div class="list">
            <Switch flat label={t('settings.suggestTagTypos')} hint={t('settings.suggestTagTypos.hint')} checked={settings.suggestTagTypos} onchange={(on) => settings.setSuggestTagTypos(on)} />
          </div>
          <fieldset class="field">
            <legend>{t('settings.tagSync')}</legend>
            <p class="note">{t('settings.tagSync.hint')}</p>
            <div class="choices">
              {#each ['auto', 'ask'] as const as option (option)}
                <label class="radio">
                  <input
                    type="radio"
                    name="tag-sync"
                    value={option}
                    checked={tagSync.mode === option}
                    onchange={() => void tagSync.setMode(option).catch(() => undefined)}
                  />
                  {t(`settings.tagSync.${option}`)}
                </label>
              {/each}
            </div>
          </fieldset>
          </section>
          <section class="group">
          <h4 class="group-title">{t('settings.forever')}</h4>
          <p class="group-desc">{t('settings.forever.hint')}</p>
          <div class="field">
            <div class="list">
              {#each FOREVER_ZONES as zone (zone)}
                {#if zone !== 'hidden' || library.tree.some((node) => node.zone === 'hidden')}
                  <Switch
                    flat
                    label={t(`zone.${zone}`)}
                    hint={t(`settings.forever.${zone}`)}
                    checked={deletePolicy.policy[zone]}
                    onchange={(on) => void deletePolicy.set(zone, on).catch(() => undefined)}
                  />
                {/if}
              {/each}
            </div>
          </div>
          </section>
        {:else if category === 'shortcuts'}
          <ShortcutSettings />
        {:else if category === 'library'}
          <LibrarySettings />
        {:else if category === 'backup'}
          <BackupSettings />
        {:else if category === 'security'}
          <section class="group first">
          <h4 class="group-title">{t('settings.zones')}</h4>
          <p class="group-desc">{t('settings.zones.hint')}</p>
          <div class="field">
            <button
              class="btn"
              type="button"
              onclick={() => {
                dialog?.close();
                onUnlockAll();
              }}
            >
              {t('master.unlockAll')}
            </button>
          </div>
          </section>
          <section class="group">
          <h4 class="group-title">{t('settings.group.lock')}</h4>
          <p class="group-desc">{t('settings.group.lock.hint')}</p>
          <div class="list">
            <Switch
              flat
              label={t('settings.masterSingle')}
              hint={t('settings.masterSingle.hint')}
              checked={protection?.masterUnlocksSingle === true}
              disabled={protection === null}
              onchange={(on) => void protect({ masterUnlocksSingle: on })}
            />
            <Switch
              flat
              label={t('settings.lockOnSleep')}
              hint={t('settings.lockOnSleep.hint')}
              checked={protection?.lockOnSleep === true}
              disabled={protection === null}
              onchange={(on) => void protect({ lockOnSleep: on })}
            />
            <Switch
              flat
              label={t('settings.lockOnScreenLock')}
              hint={t('settings.lockOnScreenLock.hint')}
              checked={protection?.lockOnScreenLock === true}
              disabled={protection === null}
              onchange={(on) => void protect({ lockOnScreenLock: on })}
            />
            <Switch
              flat
              label={t('settings.autoLock')}
              hint={t('settings.autoLock.hint')}
              checked={settings.autoLockMinutes > 0}
              onchange={(on) => settings.setAutoLockMinutes(on ? 15 : 0)}
            />
            <Reveal open={settings.autoLockMinutes > 0}>
              <label class="minutes">
                <input
                  class="input"
                  type="number"
                  min="1"
                  max={MAX_AUTO_LOCK}
                  value={settings.autoLockMinutes || 15}
                  onchange={(e) => settings.setAutoLockMinutes(Number(e.currentTarget.value) || 1)}
                />
                {t('settings.autoLock.minutes')}
              </label>
            </Reveal>
            <Switch flat label={t('settings.coverInBackground')} hint={t('settings.coverInBackground.hint')} checked={settings.coverInBackground} onchange={(on) => settings.setCoverInBackground(on)} />
            <Switch flat label={t('settings.warnOnDragOut')} hint={t('settings.warnOnDragOut.hint')} checked={settings.warnOnDragOut} onchange={(on) => settings.setWarnOnDragOut(on)} />
            <Switch flat label={t('settings.showZoneBadge')} hint={t('settings.showZoneBadge.hint')} checked={settings.showZoneBadge} onchange={(on) => settings.setShowZoneBadge(on)} />
          </div>
          </section>
          <div class="group"><PasswordSettings /></div>
        {:else}
          <MenuSettings />
        {/if}
        </div>
        {/key}
      </div>

      <div class="footer">
        <button class="btn primary" type="button" onclick={() => dialog?.close()}>
          {t('common.done')}
        </button>
      </div>
    </div>
  </div>
</dialog>

<style>
  .dialog {
    width: min(820px, calc(100vw - 32px));
    height: min(80vh, 640px);
    padding: 0;
    /* `clip`, not `hidden`: a hidden box can still be scrolled by focus, which shifted the whole dialog. */
    overflow: clip;
    color: var(--text);
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
  }
  .dialog::backdrop {
    background: rgb(0 0 0 / 0.55);
  }
  .shell {
    display: grid;
    grid-template-columns: 200px 1fr;
    height: 100%;
  }
  .cats {
    padding: 20px 10px;
    overflow-y: auto;
    background: var(--surface-2);
    border-right: 1px solid var(--border);
  }
  h2 {
    margin: 0 0 14px 10px;
    font-size: 18px;
  }
  [role='tablist'] {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .cat {
    padding: 7px 10px;
    text-align: left;
    color: var(--text-2);
    background: none;
    border: 0;
    border-radius: var(--radius-s);
    cursor: pointer;
  }
  .cat:hover {
    background: var(--surface-3);
  }
  .cat.on {
    color: var(--text);
    font-weight: 600;
    background: var(--surface-3);
  }
  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .pane {
    flex: 1;
    min-height: 0;
    padding: 20px 28px 8px;
    overflow-y: auto;
  }
  .pane-title {
    margin: 0 0 18px;
    font-size: 20px;
  }
  /* Categories made of one block already carry their own heading. */
  .single :global(h3:not(.pane-title)) {
    display: none;
  }
  /*
   * The spacing scale of this screen. Every group, card, heading and description below uses these and nothing
   * else, so two screens cannot drift apart.
   */
  .pane {
    --gap-title: 4px; /* a heading to its description */
    --gap-desc: 14px; /* a description to what it introduces */
    --gap-block: 18px; /* one block to the next inside a section */
    --gap-group: 38px; /* one section to the next */
    --pad-card: 14px; /* inside a card, all four sides */
  }
  /*
   * A fieldset's legend is drawn on the fieldset's top edge and ignores its padding, which glued titles to card
   * borders. Making it a float puts it in the normal flow, where margins and padding work like anywhere else.
   */
  .field {
    display: block;
    margin: 0 0 var(--gap-block);
    padding: 0;
    border: 0;
    min-width: 0;
  }
  legend {
    float: left;
    width: 100%;
    margin: 0 0 var(--gap-title);
    padding: 0;
    font-size: 14px;
    font-weight: 500;
    color: var(--text);
  }
  legend + * {
    clear: both;
  }
  .field > span {
    display: block;
    margin-bottom: var(--gap-title);
    font-size: 14px;
    font-weight: 500;
    color: var(--text);
  }
  .field > * + * {
    margin-top: 6px;
  }
  /*
   * One pattern for every screen: a section has a title and a short description, then its options sit in a card.
   * Thin lines only ever separate options inside a card; sections are separated by space alone.
   */
  .group {
    margin: 0 0 var(--gap-group);
    padding: 0;
  }
  .group > :global(:last-child),
  .group > .field:last-child {
    margin-bottom: 0;
  }
  .group-title {
    margin: 0 0 var(--gap-title);
    font-size: 17px;
    font-weight: 600;
    color: var(--text);
  }
  .group :global(h3) {
    font-size: 17px;
    font-weight: 600;
    color: var(--text);
  }
  .group-desc {
    margin: 0 0 var(--gap-desc);
    font-size: 12.5px;
    line-height: 1.45;
    color: var(--text-3);
  }
  /* Switch rows: the card holds them and each row's own line divides it from the next. */
  .list {
    display: flex;
    flex-direction: column;
    margin: 0 0 var(--gap-block);
    padding: 0 var(--pad-card);
    border: 1px solid color-mix(in srgb, var(--border) 80%, transparent);
    border-radius: var(--radius-m);
    background: var(--surface-2);
  }
  .group > .list:last-child {
    margin-bottom: 0;
  }
  .list :global(.row.flat) {
    padding-right: 0;
    padding-left: 0;
  }
  .list :global(.row.flat:last-child) {
    border-bottom: 0;
  }
  /* A group of radio buttons inside a card: room above and below. The row above it already draws the line. */
  .list > .field {
    margin: 0;
    padding: var(--pad-card) 0;
  }
  .list .choices {
    background: var(--surface-1);
  }
  /* The long list of extension switches folds away under one line. */
  .more > summary {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 14px 0;
    font-size: 14px;
    font-weight: 500;
    color: var(--text);
    cursor: pointer;
    list-style: none;
  }
  .more > summary::-webkit-details-marker {
    display: none;
  }
  .more > summary :global(svg) {
    color: var(--text-3);
    transition: transform var(--m-micro) ease-out;
  }
  .more[open] > summary :global(svg) {
    transform: rotate(90deg);
  }
  .more > summary:focus-visible {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  .more-body {
    border-top: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
  }
  .minutes {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 0;
    padding: 4px 0 14px;
    border-bottom: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
    color: var(--text-2);
  }
  .minutes .input {
    width: 80px;
  }
  /* One row per view: its name, then what it does, aligned down the card. */
  .list > .paging {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 0;
  }
  .list > .paging + .paging {
    border-top: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
  }
  .paging > span {
    margin: 0;
  }
  .paging > * + * {
    margin-top: 0;
  }
  .paging-controls {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .paging-pick {
    width: 220px;
  }
  .amount {
    width: 84px;
    height: 30px;
    padding: 0 8px;
    color: var(--text);
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    font: inherit;
    font-variant-numeric: tabular-nums;
  }
  .choices {
    display: flex;
    flex-direction: column;
    border: 1px solid color-mix(in srgb, var(--border) 80%, transparent);
    border-radius: var(--radius-m);
    background: var(--surface-2);
    overflow: hidden;
  }
  .radio {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 11px 14px;
    cursor: pointer;
    transition: background var(--m-micro) ease-out;
  }
  .radio + .radio {
    border-top: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
  }
  .radio:hover {
    background: var(--surface-3);
  }
  .radio input {
    accent-color: var(--accent);
  }
  .page {
    min-width: 0;
  }
  .note {
    margin: 0 0 8px;
    font-size: 12.5px;
    line-height: 1.45;
    color: var(--text-3);
  }
  .footer {
    display: flex;
    justify-content: flex-end;
    padding: 12px 28px;
    border-top: 1px solid var(--border);
  }
  .themes {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 12px;
  }
  .scheme-filter {
    display: flex;
    gap: 6px;
    margin-bottom: 12px;
  }
  .chip {
    padding: 4px 12px;
    border: 1px solid var(--border);
    border-radius: 999px;
    font-size: 12px;
    cursor: pointer;
    background: var(--surface-2);
  }
  .chip.on {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 20%, var(--surface-2));
  }
  .chip:has(input:focus-visible) {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  .chip input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }
  .pick {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px;
    cursor: pointer;
  }
  .mine {
    position: absolute;
    top: 12px;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    color: var(--text-2);
    background: color-mix(in srgb, var(--surface-1) 80%, transparent);
    cursor: pointer;
  }
  .mine:hover {
    color: var(--text);
  }
  .mine.edit {
    right: 74px;
  }
  .mine.del {
    right: 43px;
  }
  .mine.sure {
    color: var(--accent-text);
    background: var(--danger);
  }
  .theme.new {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px;
    font: inherit;
    color: var(--text);
    text-align: center;
    cursor: pointer;
  }
  .theme.new:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .swatch.plus {
    display: grid;
    place-items: center;
    flex: 1;
    min-height: 54px;
    color: var(--text-2);
    background: var(--surface-1);
    border-style: dashed;
  }
  .theme.new:hover .swatch.plus {
    color: var(--accent);
    border-color: var(--accent);
  }
  .newlabel {
    padding: 5px 8px;
    font-weight: 600;
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
  }
  .star {
    position: absolute;
    top: 12px;
    right: 12px;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    color: var(--text-2);
    background: color-mix(in srgb, var(--surface-1) 80%, transparent);
    cursor: pointer;
  }
  .star:hover {
    color: var(--text);
  }
  .star.on {
    color: var(--accent);
  }
  .star.on :global(svg) {
    fill: currentColor;
  }
  .theme {
    position: relative;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: var(--surface-2);
  }
  .theme:hover {
    border-color: var(--text-3);
  }
  .theme.on {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .theme:has(input:focus-visible) {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  .theme input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    margin: 0;
    opacity: 0;
    pointer-events: none;
  }
  .swatch {
    position: relative;
    display: block;
    height: 54px;
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
    overflow: hidden;
  }
  .swatch .bar {
    position: absolute;
    inset: auto 0 0 0;
    height: 22px;
  }
  .swatch .dot {
    position: absolute;
    top: 10px;
    left: 10px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
  }
  .label {
    font-weight: 600;
    font-size: 13px;
  }
  .desc {
    font-size: 12px;
    line-height: 1.35;
    color: var(--text-2);
  }
  .kind {
    font-size: 12px;
    color: var(--text-3);
  }
</style>
