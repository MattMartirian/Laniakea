<script lang="ts">
  /**
   * First-run wizard (docs/protected-zones.md). It is a full-window flow that cannot be skipped: `onClose` is for the
   * final "go to the app" and for the devtool preview, which sends nothing to the service and writes nothing.
   */
  import { onDestroy, tick, untrack } from 'svelte';
  import ErrorText from '../ErrorText.svelte';
  import Icon, { type IconName } from '../Icon.svelte';
  import Logo from '../Logo.svelte';
  import StrengthMeter from '../StrengthMeter.svelte';
  import WindowControls from '../WindowControls.svelte';
  import HelpDialog from './HelpDialog.svelte';
  import Reveal from '../Reveal.svelte';
  import WizardGalaxy from './WizardGalaxy.svelte';
  import RestoreBackup from '../RestoreBackup.svelte';
  import Switch from '../Switch.svelte';
  import { api } from '../../lib/api';
  import type { FolderCheck } from '../../lib/api/types';
  import { i18n, LOCALES, t } from '../../lib/i18n/index.svelte';
  import { errorText } from '../../lib/library-actions';
  import { hasNativeDialogs, pickFolder } from '../../lib/native';
  import { mFade, mStep } from '../../lib/motion/transitions';
  import { motion } from '../../lib/motion/index.svelte';
  import { backup } from '../../lib/state/backup.svelte';
  import { settings } from '../../lib/state/settings.svelte';
  import { THEMES } from '../../lib/themes';

  let { onClose, preview = false, suggested = '', lost = '', portable = false }: { onClose: () => void; preview?: boolean; suggested?: string; lost?: string; portable?: boolean } = $props();

  const STEPS = ['welcome', 'location', 'zones', 'master', 'confirm', 'zonepw', 'prefs', 'summary'] as const;
  type Step = (typeof STEPS)[number] | 'creating' | 'done' | 'extras' | 'restore' | 'find';

  // A library that is not where it was is the first thing to solve, before making another.
  const first: Step = untrack(() => lost) ? 'find' : 'welcome';
  let step = $state<Step>(first);
  let dir = $state(1);

  // What the user chooses. Nothing leaves this component until "Crear" (and never in the preview).
  let chosen = $state('');
  const folder = $derived(preview ? 'C:\\Users\\You\\Laniakea' : chosen || suggested);
  let showHidden = $state(true);
  let master = $state('');
  let repeat = $state('');
  let consent = $state(false);
  let reveal = $state(false);
  let again = $state('');
  let ownPrivate = $state(true);
  let ownHidden = $state(true);
  let pwPrivate = $state('');
  let pwHidden = $state('');
  let masterSingle = $state(true);
  let badge = $state(true);
  let autoLock = $state(false);
  let minutes = $state(15);
  /** What went wrong the last time "Crear" ran, shown on the summary so the user can go back and retry. */
  let failure = $state('');

  /**
   * The three requirements of the folder, as the service sees them. `null` while asking; `'invalid'` when
   * the path cannot be used at all. The preview asks nothing and shows them as met.
   */
  let check = $state<FolderCheck | 'invalid' | null>(null);
  const folderOk = $derived(preview || (check !== null && check !== 'invalid' && check.empty && check.writable && check.enoughSpace));
  $effect(() => {
    if (preview) return;
    const path = folder;
    check = null;
    if (!path) return;
    let current = true;
    // A short pause so typing or a quick re-pick does not ask for every intermediate path.
    const id = setTimeout(() => {
      api.setupCheck(path).then(
        (result) => current && (check = result),
        () => current && (check = 'invalid'),
      );
    }, 200);
    return () => {
      current = false;
      clearTimeout(id);
    };
  });
  /** met / unmet / not known yet, for each line of the list. */
  function requirement(index: number): 'ok' | 'bad' | 'pending' {
    if (preview) return 'ok';
    if (check === null) return 'pending';
    if (check === 'invalid') return 'bad';
    return [check.empty, check.writable, check.enoughSpace][index] ? 'ok' : 'bad';
  }

  async function pick(): Promise<void> {
    const picked = await pickFolder(t('wizard.location.dialog'), folder || undefined);
    if (picked) chosen = picked;
  }

  /** Opens a library that already exists: one that moved, or that was brought from another computer. */
  let opening = $state(false);
  let notFound = $state('');
  async function openLibrary(path: string): Promise<void> {
    opening = true;
    notFound = '';
    try {
      await api.chooseLibrary(path);
      onClose();
    } catch (err) {
      notFound = errorText(err);
    } finally {
      opening = false;
    }
  }
  async function find(): Promise<void> {
    const picked = await pickFolder(t('settings.library.pickTitle'), lost || undefined);
    if (picked) await openLibrary(picked);
  }

  const index = $derived((STEPS as readonly string[]).indexOf(step));
  const inFlow = $derived(index >= 0);
  /**
   * The step the card's frame (panel, header, footer) is drawn for. It trails `step` by the time the leaving
   * page needs to fade out, so the frame never changes under a page that is still on screen.
   */
  let settled = $state<Step>(first);
  const settling = $derived(step !== settled && (step === 'welcome' || settled === 'welcome'));
  $effect(() => {
    if (step === settled) return;
    const wait = motion.level === 'none' ? 0 : Math.round(motion.duration('view') * 0.6) + 20;
    const id = setTimeout(() => (settled = step), wait);
    return () => clearTimeout(id);
  });
  /** The welcome sits straight on the galaxy, without a panel. */
  const bare = $derived(settled === 'welcome');
  const progress = $derived(inFlow ? (index + 1) / STEPS.length : 1);

  const matches = $derived(master !== '' && master === repeat);
  const confirmed = $derived(again !== '' && again === master);
  const canNext = $derived(
    step === 'location' ? folderOk : step === 'master' ? matches && consent : step === 'confirm' ? confirmed : step === 'zonepw' ? (!ownPrivate || pwPrivate !== '') && (!ownHidden || pwHidden !== '') : true,
  );

  /**
   * The body is as tall as the page now showing (never less than the step's floor), and eases to the next
   * page's height instead of jumping. Pages are laid over each other, so the height is read from the newest
   * one. It is read every frame while the wizard is open: a size observer missed some pages, which left the
   * body at the previous step's height and cut the page off. The welcome and the first step share one height.
   */
  const SHARED = 303;
  const floor = (id: Step) => (id === 'welcome' || id === 'location' ? SHARED : 0);
  let bodyHeight = $state(SHARED);
  let bodyEl = $state<HTMLElement>();
  $effect(() => {
    let frame = 0;
    const read = (): void => {
      const pages = bodyEl?.querySelectorAll<HTMLElement>(':scope > .page');
      const page = pages?.[pages.length - 1];
      if (page) {
        const height = Math.max(floor(untrack(() => step)), Math.ceil(page.offsetHeight));
        if (height !== bodyHeight) bodyHeight = height;
      }
      frame = requestAnimationFrame(read);
    };
    frame = requestAnimationFrame(read);
    return () => cancelAnimationFrame(frame);
  });

  function go(to: Step, direction: number): void {
    dir = direction;
    step = to;
    void tick().then(() => document.querySelector<HTMLElement>('.wizard .body [autofocus], .wizard .body input:not([type=checkbox])')?.focus());
  }

  function next(): void {
    if (!inFlow || !canNext) return;
    if (step === 'summary') return void create();
    go(STEPS[index + 1], 1);
  }

  function back(): void {
    if (inFlow && index > 0) go(STEPS[index - 1], -1);
  }

  // The preview pretends to create: a short wait, and nothing is written. A real run asks the service, and
  // the bar fills toward the end while it works (making keys takes a few seconds) and completes on success.
  let made = $state(0);
  let timer: ReturnType<typeof setInterval> | undefined;
  const MIN_SHOWN = 1400;

  function wipeSecrets(): void {
    // Strings cannot be overwritten in JavaScript, so the best the page can do is drop every reference.
    master = repeat = again = pwPrivate = pwHidden = '';
  }

  function applyPreferences(): void {
    settings.setShowHiddenZone(showHidden);
    settings.setShowZoneBadge(badge);
    settings.setAutoLockMinutes(autoLock ? minutes : 0);
  }

  async function create(): Promise<void> {
    made = 0;
    failure = '';
    go('creating', 1);
    clearInterval(timer);
    if (preview) {
      timer = setInterval(() => {
        made = Math.min(100, made + 2.5);
        if (made >= 100) {
          clearInterval(timer);
          go('done', 1);
        }
      }, 90);
      return;
    }
    timer = setInterval(() => (made = Math.min(90, made + (90 - made) * 0.04 + 0.2)), 90);
    const shown = new Promise((resolve) => setTimeout(resolve, MIN_SHOWN));
    try {
      const request = {
        path: folder,
        masterPassword: master,
        ...(ownPrivate ? { privatePassword: pwPrivate } : {}),
        ...(ownHidden ? { hiddenPassword: pwHidden } : {}),
        masterUnlocksSingle: masterSingle,
      };
      await Promise.all([api.setupLibrary(request), shown]);
      clearInterval(timer);
      made = 100;
      applyPreferences();
      wipeSecrets();
      go('done', 1);
    } catch (err) {
      clearInterval(timer);
      failure = errorText(err);
      go('summary', -1);
    }
  }
  $effect(() => () => clearInterval(timer));
  // Closing the wizard, or leaving the page, drops the passwords from memory as well.
  onDestroy(wipeSecrets);

  const makingText = $derived(made < 40 ? t('wizard.creating.step1') : made < 80 ? t('wizard.creating.step2') : t('wizard.creating.step3'));

  const ZONES: { id: 'public' | 'private' | 'hidden'; icon: IconName }[] = [
    { id: 'public', icon: 'folder' },
    { id: 'private', icon: 'lock' },
    { id: 'hidden', icon: 'hidden' },
  ];

  /** The explanation window: which topic, and whether it is showing (the topic stays while it fades out). */
  type Topic = 'public' | 'private' | 'hidden' | 'showHidden' | 'autoLock' | 'ownPassword' | 'masterSingle';
  let topic = $state<Topic>('hidden');
  let helpOpen = $state(false);
  function explain(which: Topic): void {
    topic = which;
    helpOpen = true;
  }
  const topicTitle = (id: Topic) =>
    id === 'showHidden'
      ? t('wizard.zones.showHidden')
      : id === 'autoLock'
        ? t('wizard.prefs.autoLock')
        : id === 'ownPassword'
          ? t('wizard.zonepw.own')
          : id === 'masterSingle'
            ? t('wizard.prefs.masterSingle')
            : t(`wizard.zones.${id}`);

  function onKey(event: KeyboardEvent): void {
    if (helpOpen) return;
    if (event.key === 'Escape' && preview) return onClose();
    if (event.key === 'Enter' && !(event.target instanceof HTMLButtonElement) && inFlow) {
      event.preventDefault();
      next();
    }
  }

  const zoneName = (id: 'private' | 'hidden') => t(`wizard.zones.${id}`);
</script>

<svelte:window onkeydown={onKey} />

<div class="wizard" role="dialog" aria-modal="true" aria-labelledby="wizard-title" transition:mFade={{ kind: 'view' }}>
  <WizardGalaxy intensity={step === 'welcome' || step === 'creating' ? 1 : step === 'done' ? 0.7 : 0.3} speed={step === 'creating' ? 5 : 1} />

  {#if !preview}
    <!-- The window has no other title bar while this is on screen. -->
    <div class="titlebar" data-tauri-drag-region><WindowControls /></div>
  {/if}

  {#if preview}
    <button class="btn ghost preview" type="button" onclick={onClose} title={t('wizard.preview.close')}>
      {t('wizard.preview')}
      <Icon name="close" size={14} />
    </button>
  {/if}

  <div class={['card', bare && 'bare', settling && 'settling']}>
    <header>
      <Logo size={26} />
      <div class="meta">
        <span class="kicker">
          {#if inFlow}{t('wizard.step', { n: index + 1, total: STEPS.length })}{:else}Laniakea{/if}
        </span>
        <div class="progress" aria-hidden="true"><span style:width="{progress * 100}%"></span></div>
      </div>
    </header>

    <div class="body" bind:this={bodyEl} style:height="{bodyHeight}px">
      {#key step}
        <section class="page" in:mStep={{ dir }} out:mStep={{ dir, leaving: true }}>
          {#if step === 'welcome'}
            <div class="hero"><Logo size={52} /></div>
            <h2 id="wizard-title">{t('wizard.welcome.title')}</h2>
            <p class="lead">{t('wizard.welcome.body')}</p>
            <ul class="points">
              {#each [['home', 'wizard.welcome.point1'], ['lock', 'wizard.welcome.point2'], ['shield', 'wizard.welcome.point3']] as [icon, key] (key)}
                <li><span class="dot"><Icon name={icon as IconName} size={16} /></span>{t(key)}</li>
              {/each}
            </ul>
          {:else if step === 'location'}
            <h2 id="wizard-title">{t('wizard.location.title')}</h2>
            <p class="lead">{t(portable ? 'wizard.location.portable' : 'wizard.location.body')}</p>
            <span class="field-label">{t('wizard.location.field')}</span>
            <div class="path">
              <code title={folder}>{folder}</code>
              {#if !portable && (preview || hasNativeDialogs())}
                <button class="btn" type="button" onclick={() => void pick()}>{t('wizard.location.change')}</button>
              {/if}
            </div>
            <ul class="checks">
              {#each ['wizard.location.check1', 'wizard.location.check2', 'wizard.location.check3'] as key, i (key)}
                <li style:--i={i} class={requirement(i)}>
                  <span class="tick">{#if requirement(i) === 'ok'}<Icon name="check" size={14} />{:else if requirement(i) === 'bad'}<Icon name="close" size={14} />{:else}<span class="wait"></span>{/if}</span>{t(key)}
                </li>
              {/each}
            </ul>
            <ErrorText text={check === 'invalid' ? t('wizard.location.invalid') : ''} small />
          {:else if step === 'zones'}
            <h2 id="wizard-title">{t('wizard.zones.title')}</h2>
            <p class="lead">{t('wizard.zones.body')}</p>
            <div class="zones">
              {#each ZONES as zone, i (zone.id)}
                <div class={['zone', zone.id]} style:--i={i}>
                  <span class="zone-icon"><Icon name={zone.icon} size={20} /></span>
                  <strong>{t(`wizard.zones.${zone.id}`)}</strong>
                  <small>{t(`wizard.zones.${zone.id}.body`)}</small>
                  <button class="btn icon ghost zone-ask" type="button" aria-label={t('wizard.help')} title={t('wizard.help')} onclick={() => explain(zone.id)}>
                    <Icon name="help" size={20} />
                  </button>
                </div>
              {/each}
            </div>
            <Switch bind:checked={showHidden} label={t('wizard.zones.showHidden')} hint={t('wizard.zones.showHidden.hint')} onhelp={() => explain('showHidden')} />
          {:else if step === 'master'}
            <h2 id="wizard-title">{t('wizard.master.title')}</h2>
            <p class="lead">{t('wizard.master.body')}</p>
            <label class="field">
              <span class="field-label">{t('wizard.master.field')}</span>
              <span class="secret">
                <input class="input" type={reveal ? 'text' : 'password'} autocomplete="new-password" spellcheck="false" bind:value={master} />
                <button class="btn icon ghost eye" type="button" aria-label={reveal ? t('wizard.master.hide') : t('wizard.master.show')} onclick={() => (reveal = !reveal)}>
                  <Icon name={reveal ? 'hidden' : 'eye'} size={18} />
                </button>
              </span>
            </label>
            <StrengthMeter password={master} />
            <label class="field">
              <span class="field-label">{t('wizard.master.repeat')}</span>
              <span class="secret">
                <input class="input" type={reveal ? 'text' : 'password'} autocomplete="new-password" spellcheck="false" bind:value={repeat} />
                <button class="btn icon ghost eye" type="button" tabindex="-1" aria-label={reveal ? t('wizard.master.hide') : t('wizard.master.show')} onclick={() => (reveal = !reveal)}>
                  <Icon name={reveal ? 'hidden' : 'eye'} size={18} />
                </button>
              </span>
              <div class="pull"><Reveal open={repeat !== '' && !matches}><p class="mismatch">{t('master.mismatch')}</p></Reveal></div>
            </label>
            <div class="warning" role="alert">
              <span class="warn-icon"><Icon name="shield" size={20} /></span>
              <div>
                <strong>{t('wizard.master.warning.title')}</strong>
                <p>{t('wizard.master.warning.body')}</p>
              </div>
            </div>
            <Switch bind:checked={consent} label={t('wizard.master.consent')} />
          {:else if step === 'confirm'}
            <h2 id="wizard-title">{t('wizard.confirm.title')}</h2>
            <p class="lead">{t('wizard.confirm.body')}</p>
            <label class="field">
              <span class="field-label">{t('wizard.confirm.field')}</span>
              <input class="input" type="password" autocomplete="off" spellcheck="false" bind:value={again} />
            </label>
            <p class={['verdict', confirmed && 'ok']} aria-live="polite">
              {#if again !== ''}
                <Icon name={confirmed ? 'check' : 'minus'} size={14} />
                {confirmed ? t('wizard.confirm.match') : t('wizard.confirm.differs')}
              {/if}
            </p>
          {:else if step === 'zonepw'}
            <h2 id="wizard-title">{t('wizard.zonepw.title')}</h2>
            <p class="lead">{t('wizard.zonepw.body')}</p>
            <div class="zoneboxes">
              {#each [{ id: 'private', icon: 'lock' }, { id: 'hidden', icon: 'hidden' }] as zone (zone.id)}
                <div class="zonebox">
                  <div class="zonehead">
                    <span class="zone-icon"><Icon name={zone.icon as IconName} size={18} /></span>
                    <strong>{zoneName(zone.id as 'private' | 'hidden')}</strong>
                  </div>
                  {#if zone.id === 'private'}
                    <Switch bind:checked={ownPrivate} label={t('wizard.zonepw.own')} onhelp={() => explain('ownPassword')} />
                  {:else}
                    <Switch bind:checked={ownHidden} label={t('wizard.zonepw.own')} onhelp={() => explain('ownPassword')} />
                  {/if}
                  <Reveal open={zone.id === 'private' ? ownPrivate : ownHidden}>
                    <input class="input" type="password" autocomplete="new-password" spellcheck="false" aria-label={t('wizard.zonepw.field', { zone: zoneName(zone.id as 'private' | 'hidden') })} placeholder={t('wizard.zonepw.field', { zone: zoneName(zone.id as 'private' | 'hidden') })} bind:value={() => (zone.id === 'private' ? pwPrivate : pwHidden), (v) => (zone.id === 'private' ? (pwPrivate = v) : (pwHidden = v))} />
                  </Reveal>
                  <Reveal open={!(zone.id === 'private' ? ownPrivate : ownHidden)}>
                    <p class="usemaster">{t('wizard.zonepw.off')}</p>
                  </Reveal>
                </div>
              {/each}
            </div>
          {:else if step === 'prefs'}
            <h2 id="wizard-title">{t('wizard.prefs.title')}</h2>
            <p class="lead">{t('wizard.prefs.body')}</p>
            <div class="own">
              <Switch bind:checked={masterSingle} label={t('wizard.prefs.masterSingle')} hint={t('wizard.prefs.masterSingle.hint')} onhelp={() => explain('masterSingle')} />
              <Switch bind:checked={badge} label={t('wizard.prefs.badge')} hint={t('wizard.prefs.badge.hint')} />
              <Switch bind:checked={autoLock} label={t('wizard.prefs.autoLock')} hint={t('wizard.prefs.autoLock.hint')} onhelp={() => explain('autoLock')} />
              <div class="pull ten">
                <Reveal open={autoLock}>
                  <div class="slider">
                    <input type="range" min="1" max="120" step="1" bind:value={minutes} aria-label={t('wizard.prefs.autoLock')} />
                    <output>{t('wizard.prefs.minutes', { n: minutes })}</output>
                  </div>
                </Reveal>
              </div>
            </div>
          {:else if step === 'summary'}
            <h2 id="wizard-title">{t('wizard.summary.title')}</h2>
            <p class="lead">{t('wizard.summary.body')}</p>
            <ErrorText text={failure} small />
            <dl class="summary">
              <dt>{t('wizard.summary.folder')}</dt><dd class="mono">{folder}</dd>
              <dt>{t('wizard.summary.zones')}</dt><dd>{t('wizard.summary.zones.value')}</dd>
              <dt>{t('wizard.summary.hidden')}</dt><dd>{showHidden ? t('wizard.yes') : t('wizard.no')}</dd>
              <dt>{t('wizard.summary.own')}</dt>
              <dd>{ownPrivate || ownHidden ? [ownPrivate && zoneName('private'), ownHidden && zoneName('hidden')].filter(Boolean).join(', ') : t('wizard.summary.own.none')}</dd>
              <dt>{t('wizard.summary.masterSingle')}</dt><dd>{masterSingle ? t('wizard.yes') : t('wizard.no')}</dd>
              <dt>{t('wizard.summary.badge')}</dt><dd>{badge ? t('wizard.yes') : t('wizard.no')}</dd>
              <dt>{t('wizard.summary.autoLock')}</dt><dd>{autoLock ? t('wizard.summary.autoLock.on', { n: minutes }) : t('wizard.summary.autoLock.off')}</dd>
            </dl>
            <p class="final-warning"><Icon name="shield" size={16} />{t('wizard.summary.warning')}</p>
          {:else if step === 'restore'}
            <h2 id="wizard-title">{t('backup.restore.title')}</h2>
            <p class="lead">{t('wizard.restore.body')}</p>
            <RestoreBackup />
          {:else if step === 'find'}
            <h2 id="wizard-title">{t(portable ? 'wizard.find.portable.title' : lost ? 'wizard.find.lost.title' : 'wizard.find.title')}</h2>
            <p class="lead">{t(portable ? 'wizard.find.portable.body' : lost ? 'wizard.find.lost.body' : 'wizard.find.body')}</p>
            {#if lost}
              <span class="field-label">{t(portable ? 'wizard.location.field' : 'wizard.find.lost.field')}</span>
              <div class="path">
                <code title={lost}>{lost}</code>
                <button class="btn" type="button" disabled={opening} onclick={() => void openLibrary(lost)}>{t('wizard.find.retry')}</button>
              </div>
            {/if}
            <ErrorText text={notFound} small reserve />
          {:else if step === 'creating'}
            <h2 id="wizard-title">{t('wizard.creating.title')}</h2>
            <div class="making" aria-live="polite">
              <p class="lead">{makingText}</p>
              <div class="bar" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(made)}><span style:width="{made}%"></span></div>
            </div>
          {:else if step === 'done'}
            <div class="done">
              <svg class="seal" viewBox="0 0 52 52" aria-hidden="true">
                <circle cx="26" cy="26" r="23" />
                <path d="M15 27l8 8 15-17" />
              </svg>
              <h2 id="wizard-title">{t('wizard.done.title')}</h2>
              <p class="lead">{t('wizard.done.body')}</p>
            </div>
          {:else if step === 'extras'}
            <h2 id="wizard-title">{t('wizard.extras.title')}</h2>
            <p class="lead">{t('wizard.extras.body')}</p>
            <span class="field-label">{t('wizard.extras.language')}</span>
            <div class="chips" role="radiogroup" aria-label={t('wizard.extras.language')}>
              {#each LOCALES as option (option.id)}
                <button class={['chip', i18n.locale === option.id && 'on']} type="button" role="radio" aria-checked={i18n.locale === option.id} onclick={() => i18n.set(option.id)}>{option.label}</button>
              {/each}
            </div>
            <span class="field-label">{t('wizard.extras.theme')}</span>
            <div class="themes" role="radiogroup" aria-label={t('wizard.extras.theme')}>
              {#each THEMES as theme (theme.id)}
                <button
                  class={['theme', settings.theme === theme.id && 'on']}
                  type="button"
                  role="radio"
                  aria-checked={settings.theme === theme.id}
                  title={theme.name[i18n.locale]}
                  aria-label={theme.name[i18n.locale]}
                  onclick={() => settings.setTheme(theme.id)}
                >
                  <span class="swatch" style:background="linear-gradient(135deg, {theme.swatch[0]} 0 45%, {theme.swatch[1]} 45% 70%, {theme.swatch[2]} 70%)"></span>
                </button>
              {/each}
            </div>
          {/if}
        </section>
      {/key}
    </div>

    <footer>
      {#if settled === 'welcome'}
        <div class="entry">
          <button class="btn primary start" type="button" onclick={next}>{t('wizard.start')}</button>
          {#if !preview && !portable && hasNativeDialogs()}
            <button class="btn ghost" type="button" onclick={() => go('find', 1)}>{t('wizard.find')}</button>
            <button class="btn ghost" type="button" onclick={() => go('restore', 1)}>{t('wizard.restore')}</button>
          {/if}
        </div>
      {:else if inFlow}
        <button class="btn" type="button" onclick={back}>{t('wizard.back')}</button>
        <button class="btn primary" type="button" disabled={!canNext} onclick={next}>
          {step === 'summary' ? t('wizard.summary.create') : t('wizard.next')}
        </button>
      {:else if step === 'restore'}
        <button class="btn" type="button" disabled={backup.running} onclick={() => go('welcome', -1)}>{t('wizard.back')}</button>
        <span></span>
      {:else if step === 'find'}
        <!-- The portable program has no other place to start a new one. -->
        {#if portable}
          <span></span>
        {:else}
          <button class="btn" type="button" disabled={opening} onclick={() => go('welcome', -1)}>{t(lost ? 'wizard.find.new' : 'wizard.back')}</button>
        {/if}
        {#if hasNativeDialogs() && !portable}
          <button class="btn primary" type="button" disabled={opening} onclick={() => void find()}>{opening ? t('setup.busy') : t('wizard.find.pick')}</button>
        {:else}
          <span></span>
        {/if}
      {:else if step === 'done'}
        <button class="btn ghost" type="button" onclick={() => go('extras', 1)}>{t('wizard.done.more')}</button>
        <button class="btn primary" type="button" onclick={onClose}>{t('wizard.done.enter')}</button>
      {:else if step === 'extras'}
        <span></span>
        <button class="btn primary" type="button" onclick={onClose}>{t('wizard.done.enter')}</button>
      {:else}
        <span></span><span></span>
      {/if}
    </footer>
  </div>

  <HelpDialog open={helpOpen} title={topicTitle(topic)} onClose={() => (helpOpen = false)}>
    {#each t(`wizard.help.${topic}`).split('\n\n') as paragraph (paragraph)}
      <p>{paragraph}</p>
    {/each}
  </HelpDialog>
</div>

<style>
  /* The look follows the app's own first-run panel: flat surfaces, a hairline border, the standard buttons. */
  .wizard {
    position: fixed;
    inset: 0;
    z-index: 300;
    display: grid;
    place-items: center;
    padding: 24px;
    overflow: auto;
    background:
      radial-gradient(circle at 30% 20%, color-mix(in srgb, var(--accent) 14%, transparent), transparent 55%),
      var(--bg);
    color: var(--text);
  }
  /* Over the card when a small window makes it scroll, so the window can always be moved and closed. */
  .titlebar {
    position: fixed;
    inset: 0 0 auto;
    z-index: 6;
    display: flex;
    justify-content: flex-end;
    height: 52px;
  }
  .preview {
    position: absolute;
    top: 12px;
    right: 12px;
    z-index: 2;
    height: 28px;
    color: var(--text-3);
    font-size: 12px;
  }

  .card {
    position: relative;
    z-index: 1;
    width: min(560px, 100%);
    display: flex;
    flex-direction: column;
    gap: 20px;
    padding: 32px;
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
    background: var(--surface-1);
    box-shadow: 0 24px 64px rgb(0 0 0 / 0.35);
    transition:
      background-color var(--m-view) ease-out,
      border-color var(--m-view) ease-out,
      box-shadow var(--m-view) ease-out;
  }
  /* The welcome: no panel, just the words over the galaxy, with the sky dimmed behind them so they read. */
  .card.bare {
    align-items: center;
    text-align: center;
    border-color: transparent;
    background: radial-gradient(ellipse at center, color-mix(in srgb, var(--bg) 78%, transparent) 38%, transparent 72%);
    box-shadow: none;
  }
  /* The header keeps its room (only hidden) so the card is the same size on the welcome and on the next step. */
  .card.bare header {
    visibility: hidden;
  }
  .card.bare .page {
    align-items: center;
  }
  .hero {
    margin-bottom: 4px;
  }
  .start {
    padding: 0 28px;
  }

  header,
  footer {
    transition: opacity var(--m-micro) ease-out;
  }
  .settling header,
  .settling footer {
    opacity: 0;
    pointer-events: none;
  }
  header {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .kicker {
    flex: none;
    font-size: 12px;
    color: var(--text-3);
  }
  .progress {
    flex: 1;
    height: 3px;
    border-radius: 2px;
    background: var(--surface-3);
    overflow: hidden;
  }
  .progress span {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width calc(var(--m-view) * 1.5) ease-out;
  }

  /* Pages share one grid cell so the leaving and the arriving step overlap while they cross-fade. */
  .body {
    position: relative;
    align-self: stretch;
    overflow: clip;
    overflow-clip-margin: 8px;
    transition: height calc(var(--m-view) * 1.1) cubic-bezier(0.3, 0.8, 0.3, 1);
  }
  .page {
    position: absolute;
    inset: 0 0 auto 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
  }
  h2 {
    margin: 0;
    font-size: 22px;
  }
  .lead {
    margin: 0;
    color: var(--text-2);
  }
  .card.bare h2 {
    font-size: 28px;
    font-weight: 700;
  }
  .card.bare .lead {
    font-size: 16px;
  }
  .field-label {
    font-weight: 600;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .secret {
    position: relative;
    display: block;
  }
  .secret .input {
    width: 100%;
    padding-right: 40px;
  }
  /* The webview draws its own reveal button; ours replaces it. */
  .secret .input::-ms-reveal,
  .secret .input::-ms-clear {
    display: none;
  }
  .secret .eye {
    position: absolute;
    top: 0;
    right: 0;
    height: 100%;
  }
  .zoneboxes {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .zonebox {
    display: flex;
    flex-direction: column;
    padding: 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: var(--surface-1);
  }
  .zonehead {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 10px;
  }
  .usemaster {
    margin: 0;
    color: var(--text-2);
    font-size: 13px;
  }
  .note {
    margin: 0;
    color: var(--text-3);
    font-size: 13px;
  }

  footer {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }
  .card.bare footer {
    justify-content: center;
  }

  /* Welcome */
  .points {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 4px 0;
    padding: 14px 18px;
    list-style: none;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: color-mix(in srgb, var(--surface-1) 80%, transparent);
    text-align: left;
  }
  .points li {
    display: flex;
    align-items: center;
    gap: 12px;
    color: var(--text-2);
  }
  .dot {
    display: inline-flex;
    color: var(--accent);
  }

  /* Location */
  .path {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .path code {
    flex: 1;
    min-width: 0;
    padding: 9px 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
    background: var(--surface-2);
    font-size: 13px;
  }
  .checks {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-top: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
    color: var(--text-2);
  }
  .checks li {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .tick {
    display: inline-flex;
    width: 14px;
    height: 14px;
    align-items: center;
    justify-content: center;
    color: var(--success);
  }
  .checks .bad {
    color: var(--text);
  }
  .checks .bad .tick {
    color: var(--danger);
  }
  .checks .pending .tick {
    color: var(--text-3);
  }
  .wait {
    width: 10px;
    height: 10px;
    border: 2px solid var(--border);
    border-top-color: var(--text-3);
    border-radius: 50%;
  }
  /* It turns only while motion is on; at "none" it stands still. */
  :global([data-motion]:not([data-motion='none'])) .wait {
    animation: spin 0.9s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .entry {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    width: 100%;
  }

  /* Zones */
  .zones {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 10px;
  }
  .zone {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: var(--surface-2);
  }
  .zone small {
    color: var(--text-2);
  }
  .zone {
    position: relative;
  }
  .zone-ask {
    position: absolute;
    top: 6px;
    right: 6px;
    width: 30px;
    height: 30px;
    color: var(--text-2);
  }
  .zone-ask:hover {
    color: var(--accent);
  }
  .zone-icon {
    display: inline-flex;
    color: var(--accent);
  }

  /* Master */
  /* A hidden Reveal still sits in its parent's gap; this takes that gap back. */
  .pull {
    margin-top: -6px;
  }
  .pull.ten {
    margin-top: -10px;
  }
  .mismatch {
    margin: 0;
    color: var(--danger);
    font-size: 13px;
  }
  .warning {
    display: flex;
    gap: 12px;
    padding: 12px 14px;
    border: 1px solid var(--danger);
    border-radius: var(--radius-m);
    background: color-mix(in srgb, var(--danger) 9%, var(--surface-1));
  }
  .warning strong {
    color: var(--danger);
  }
  .warning p {
    margin: 4px 0 0;
    font-size: 13px;
    line-height: 1.5;
  }
  .warn-icon {
    display: inline-flex;
    color: var(--danger);
  }

  /* Confirm */
  .verdict {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 1.5em;
    margin: 0;
    color: var(--text-3);
    font-size: 13px;
  }
  .verdict.ok {
    color: var(--success);
  }

  /* Optional passwords and preferences */
  .own {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .slider {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .slider input {
    flex: 1;
    accent-color: var(--accent);
  }
  .slider output {
    min-width: 64px;
    text-align: right;
    color: var(--text-2);
    font-variant-numeric: tabular-nums;
  }

  /* Summary */
  .summary {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 8px 18px;
    margin: 0;
    padding: 14px 16px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: var(--surface-2);
    font-size: 13px;
  }
  .summary dt {
    color: var(--text-3);
  }
  .summary dd {
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .mono {
    font-family: ui-monospace, monospace;
    font-size: 12px;
  }
  .final-warning {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    margin: 0;
    color: var(--warning);
    font-size: 13px;
  }

  /* Creating: the galaxy behind turns faster while this shows. */
  .making {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 14px;
    padding-top: 40px;
  }
  .making .lead {
    text-align: center;
  }
  .bar {
    height: 4px;
    border-radius: 2px;
    background: var(--surface-3);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width var(--m-micro) linear;
  }

  /* Done */
  .done {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding-top: 36px;
    text-align: center;
  }
  .seal {
    width: 64px;
    height: 64px;
    fill: none;
    stroke: var(--success);
    stroke-width: 2.4;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .seal path {
    stroke-dasharray: 40;
  }
  :global([data-motion='full']) .seal circle {
    stroke-dasharray: 145;
    animation: ring 700ms ease-out both;
  }
  :global([data-motion='full']) .seal path {
    animation: draw 500ms 400ms ease-out both;
  }
  @keyframes ring {
    from {
      stroke-dashoffset: 145;
    }
  }
  @keyframes draw {
    from {
      stroke-dashoffset: 40;
    }
  }

  /* Extras */
  .chips {
    display: flex;
    gap: 8px;
  }
  .chip {
    height: 32px;
    padding: 0 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius-s);
    background: var(--surface-2);
    transition:
      border-color var(--m-micro) ease-out,
      background-color var(--m-micro) ease-out;
  }
  .chip.on {
    border-color: var(--accent);
    background: var(--surface-3);
  }
  .themes {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(38px, 1fr));
    gap: 8px;
  }
  .theme {
    padding: 3px;
    border: 2px solid transparent;
    border-radius: var(--radius-m);
    background: none;
    transition: border-color var(--m-micro) ease-out;
  }
  .swatch {
    display: block;
    height: 26px;
    border-radius: var(--radius-s);
    border: 1px solid var(--border);
  }
  .theme.on {
    border-color: var(--accent);
  }

  @media (max-width: 560px) {
    .card {
      padding: 22px 18px;
    }
    .zones {
      grid-template-columns: 1fr;
    }
  }
</style>
