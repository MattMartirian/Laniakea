<script lang="ts">
  /**
   * First-run wizard. VISUAL ONLY for now: nothing is sent to the service and nothing is written, so it can
   * be judged on its looks first (docs/protected-zones.md). It is a full-window flow that cannot be skipped;
   * `onClose` exists for the devtool preview and for the final "go to the app".
   */
  import { tick } from 'svelte';
  import Icon, { type IconName } from '../Icon.svelte';
  import Logo from '../Logo.svelte';
  import StrengthMeter from '../StrengthMeter.svelte';
  import Switch from './Switch.svelte';
  import { i18n, LOCALES, t } from '../../lib/i18n/index.svelte';
  import { mCollapse, mFade, mStep } from '../../lib/motion/transitions';
  import { settings } from '../../lib/state/settings.svelte';
  import { THEMES } from '../../lib/themes';

  let { onClose, preview = false }: { onClose: () => void; preview?: boolean } = $props();

  const STEPS = ['welcome', 'location', 'zones', 'master', 'confirm', 'zonepw', 'prefs', 'summary'] as const;
  type Step = (typeof STEPS)[number] | 'creating' | 'done' | 'extras';

  let step = $state<Step>('welcome');
  let dir = $state(1);

  // What the user chooses. Nothing leaves this component yet.
  const folder = 'C:\\Users\\You\\Laniakea';
  let showHidden = $state(true);
  let master = $state('');
  let repeat = $state('');
  let consent = $state(false);
  let reveal = $state(false);
  let again = $state('');
  let ownPrivate = $state(false);
  let ownHidden = $state(false);
  let pwPrivate = $state('');
  let pwHidden = $state('');
  let masterSingle = $state(true);
  let badge = $state(true);
  let autoLock = $state(false);
  let minutes = $state(15);

  const index = $derived((STEPS as readonly string[]).indexOf(step));
  const inFlow = $derived(index >= 0);
  const progress = $derived(inFlow ? (index + 1) / STEPS.length : 1);

  const matches = $derived(master !== '' && master === repeat);
  const confirmed = $derived(again !== '' && again === master);
  const canNext = $derived(
    step === 'master' ? matches && consent : step === 'confirm' ? confirmed : step === 'zonepw' ? (!ownPrivate || pwPrivate !== '') && (!ownHidden || pwHidden !== '') : true,
  );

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

  // The creation is pretended for the visual preview: a short, honest-looking wait.
  let made = $state(0);
  let timer: ReturnType<typeof setInterval> | undefined;
  function create(): void {
    made = 0;
    go('creating', 1);
    clearInterval(timer);
    timer = setInterval(() => {
      made = Math.min(100, made + 2.5);
      if (made >= 100) {
        clearInterval(timer);
        go('done', 1);
      }
    }, 90);
  }
  $effect(() => () => clearInterval(timer));

  const makingText = $derived(made < 40 ? t('wizard.creating.step1') : made < 80 ? t('wizard.creating.step2') : t('wizard.creating.step3'));

  const ZONES: { id: 'public' | 'private' | 'hidden'; icon: IconName }[] = [
    { id: 'public', icon: 'folder' },
    { id: 'private', icon: 'lock' },
    { id: 'hidden', icon: 'hidden' },
  ];

  function onKey(event: KeyboardEvent): void {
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
  <div class="aura" aria-hidden="true"><span class="blob a"></span><span class="blob b"></span><span class="blob c"></span></div>

  {#if preview}
    <button class="preview" type="button" onclick={onClose} title={t('wizard.preview.close')}>
      <Icon name="sparkles" size={14} />
      {t('wizard.preview')}
      <Icon name="close" size={14} />
    </button>
  {/if}

  <div class="card">
    <header>
      <div class="mark"><Logo size={34} /></div>
      <div class="meta">
        <span class="kicker">
          {#if inFlow}{t('wizard.step', { n: index + 1, total: STEPS.length })}{:else}Laniakea{/if}
        </span>
        <div class="progress" aria-hidden="true"><span style:width="{progress * 100}%"></span></div>
      </div>
    </header>

    <div class="body">
      {#key step}
        <section class="page" in:mStep={{ dir }} out:mStep={{ dir, leaving: true }}>
          {#if step === 'welcome'}
            <h2 id="wizard-title">{t('wizard.welcome.title')}</h2>
            <p class="lead">{t('wizard.welcome.body')}</p>
            <ul class="points">
              {#each [['home', 'wizard.welcome.point1'], ['lock', 'wizard.welcome.point2'], ['shield', 'wizard.welcome.point3']] as [icon, key] (key)}
                <li><span class="dot"><Icon name={icon as IconName} size={16} /></span>{t(key)}</li>
              {/each}
            </ul>
          {:else if step === 'location'}
            <h2 id="wizard-title">{t('wizard.location.title')}</h2>
            <p class="lead">{t('wizard.location.body')}</p>
            <span class="field-label">{t('wizard.location.field')}</span>
            <div class="path">
              <Icon name="folder" size={18} />
              <code>{folder}</code>
              <button class="btn" type="button">{t('wizard.location.change')}</button>
            </div>
            <ul class="checks">
              {#each ['wizard.location.check1', 'wizard.location.check2', 'wizard.location.check3'] as key, i (key)}
                <li style:--i={i}><span class="tick"><Icon name="check" size={14} /></span>{t(key)}</li>
              {/each}
            </ul>
          {:else if step === 'zones'}
            <h2 id="wizard-title">{t('wizard.zones.title')}</h2>
            <p class="lead">{t('wizard.zones.body')}</p>
            <div class="zones">
              {#each ZONES as zone, i (zone.id)}
                <div class={['zone', zone.id]} style:--i={i}>
                  <span class="zone-icon"><Icon name={zone.icon} size={20} /></span>
                  <strong>{t(`wizard.zones.${zone.id}`)}</strong>
                  <small>{t(`wizard.zones.${zone.id}.body`)}</small>
                </div>
              {/each}
            </div>
            <Switch bind:checked={showHidden} label={t('wizard.zones.showHidden')} hint={t('wizard.zones.showHidden.hint')} />
          {:else if step === 'master'}
            <h2 id="wizard-title">{t('wizard.master.title')}</h2>
            <p class="lead">{t('wizard.master.body')}</p>
            <label class="field">
              <span class="field-label">{t('wizard.master.field')}</span>
              <span class="secret">
                <input class="input" type={reveal ? 'text' : 'password'} autocomplete="new-password" spellcheck="false" bind:value={master} />
                <button class="btn icon ghost" type="button" aria-label={reveal ? t('wizard.master.hide') : t('wizard.master.show')} onclick={() => (reveal = !reveal)}>
                  <Icon name={reveal ? 'hidden' : 'eye'} size={18} />
                </button>
              </span>
            </label>
            <StrengthMeter password={master} />
            <label class="field">
              <span class="field-label">{t('wizard.master.repeat')}</span>
              <input class="input" type={reveal ? 'text' : 'password'} autocomplete="new-password" spellcheck="false" bind:value={repeat} />
            </label>
            {#if repeat !== '' && !matches}<p class="mismatch" transition:mFade>{t('master.mismatch')}</p>{/if}
            <div class="warning" role="alert">
              <span class="warn-icon"><Icon name="shield" size={20} /></span>
              <div>
                <strong>{t('wizard.master.warning.title')}</strong>
                <p>{t('wizard.master.warning.body')}</p>
              </div>
            </div>
            <label class="consent">
              <input type="checkbox" bind:checked={consent} />
              <span>{t('wizard.master.consent')}</span>
            </label>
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
            <div class="own">
              <Switch bind:checked={ownPrivate} label={t('wizard.zonepw.own', { zone: zoneName('private') })} />
              {#if ownPrivate}
                <input class="input" type="password" autocomplete="new-password" spellcheck="false" placeholder={t('wizard.zonepw.field', { zone: zoneName('private') })} bind:value={pwPrivate} transition:mCollapse />
              {/if}
              <Switch bind:checked={ownHidden} label={t('wizard.zonepw.own', { zone: zoneName('hidden') })} />
              {#if ownHidden}
                <input class="input" type="password" autocomplete="new-password" spellcheck="false" placeholder={t('wizard.zonepw.field', { zone: zoneName('hidden') })} bind:value={pwHidden} transition:mCollapse />
              {/if}
            </div>
            <p class="note">{t('wizard.zonepw.note')}</p>
          {:else if step === 'prefs'}
            <h2 id="wizard-title">{t('wizard.prefs.title')}</h2>
            <p class="lead">{t('wizard.prefs.body')}</p>
            <div class="own">
              <Switch bind:checked={masterSingle} label={t('wizard.prefs.masterSingle')} hint={t('wizard.prefs.masterSingle.hint')} />
              <Switch bind:checked={badge} label={t('wizard.prefs.badge')} hint={t('wizard.prefs.badge.hint')} />
              <Switch bind:checked={autoLock} label={t('wizard.prefs.autoLock')} hint={t('wizard.prefs.autoLock.hint')} />
              {#if autoLock}
                <div class="slider" transition:mCollapse>
                  <input type="range" min="1" max="120" step="1" bind:value={minutes} aria-label={t('wizard.prefs.autoLock')} />
                  <output>{t('wizard.prefs.minutes', { n: minutes })}</output>
                </div>
              {/if}
            </div>
          {:else if step === 'summary'}
            <h2 id="wizard-title">{t('wizard.summary.title')}</h2>
            <p class="lead">{t('wizard.summary.body')}</p>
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
          {:else if step === 'creating'}
            <h2 id="wizard-title">{t('wizard.creating.title')}</h2>
            <div class="making" aria-live="polite">
              <div class="orbit" aria-hidden="true"><Logo size={56} /></div>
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
      {#if step === 'welcome'}
        <span></span>
        <button class="btn primary big" type="button" onclick={next}>{t('wizard.start')}</button>
      {:else if inFlow}
        <button class="btn ghost" type="button" onclick={back}>{t('wizard.back')}</button>
        <button class="btn primary big" type="button" disabled={!canNext} onclick={next}>
          {step === 'summary' ? t('wizard.summary.create') : t('wizard.next')}
        </button>
      {:else if step === 'done'}
        <button class="btn ghost" type="button" onclick={() => go('extras', 1)}>{t('wizard.done.more')}</button>
        <button class="btn primary big" type="button" onclick={onClose}>{t('wizard.done.enter')}</button>
      {:else if step === 'extras'}
        <span></span>
        <button class="btn primary big" type="button" onclick={onClose}>{t('wizard.done.enter')}</button>
      {:else}
        <span></span><span></span>
      {/if}
    </footer>
  </div>
</div>

<style>
  .wizard {
    position: fixed;
    inset: 0;
    z-index: 300;
    display: grid;
    place-items: center;
    padding: 24px;
    overflow: auto;
    background: var(--bg);
    color: var(--text);
  }

  /* Slow, soft colour behind the card. It drifts only when full motion is on. */
  .aura {
    position: absolute;
    inset: 0;
    overflow: hidden;
    pointer-events: none;
  }
  .blob {
    position: absolute;
    border-radius: 50%;
    filter: blur(90px);
    opacity: 0.32;
  }
  .a {
    width: 46vmax;
    height: 46vmax;
    left: -12vmax;
    top: -16vmax;
    background: radial-gradient(circle, var(--accent), transparent 68%);
  }
  .b {
    width: 38vmax;
    height: 38vmax;
    right: -10vmax;
    bottom: -14vmax;
    background: radial-gradient(circle, var(--kind-note), transparent 68%);
  }
  .c {
    width: 26vmax;
    height: 26vmax;
    right: 24vw;
    top: 8vh;
    opacity: 0.16;
    background: radial-gradient(circle, var(--kind-audio), transparent 68%);
  }
  :global([data-motion='full']) .blob {
    animation: drift 30s ease-in-out infinite alternate;
  }
  :global([data-motion='full']) .b {
    animation-duration: 38s;
    animation-delay: -9s;
  }
  :global([data-motion='full']) .c {
    animation-duration: 46s;
    animation-delay: -17s;
  }
  @keyframes drift {
    to {
      transform: translate3d(7vmax, 5vmax, 0) scale(1.12);
    }
  }

  .preview {
    position: absolute;
    top: 14px;
    right: 14px;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 10px;
    border: 1px dashed var(--warning);
    border-radius: 14px;
    color: var(--warning);
    background: color-mix(in srgb, var(--surface-1) 80%, transparent);
    font-size: 12px;
  }

  .card {
    position: relative;
    width: min(600px, 100%);
    display: flex;
    flex-direction: column;
    gap: 22px;
    padding: 30px 38px 26px;
    border: 1px solid color-mix(in srgb, var(--border) 80%, var(--accent));
    border-radius: 22px;
    background: color-mix(in srgb, var(--surface-1) 86%, transparent);
    backdrop-filter: blur(22px) saturate(1.2);
    box-shadow:
      0 1px 0 color-mix(in srgb, var(--text) 6%, transparent) inset,
      0 24px 80px -20px rgb(0 0 0 / 0.55);
  }

  header {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  .mark {
    display: grid;
    place-items: center;
    width: 52px;
    height: 52px;
    border-radius: 16px;
    background: color-mix(in srgb, var(--accent) 14%, var(--surface-2));
    border: 1px solid color-mix(in srgb, var(--accent) 35%, var(--border));
    box-shadow: 0 0 28px -6px color-mix(in srgb, var(--accent) 55%, transparent);
  }
  .meta {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .kicker {
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--text-2);
  }
  .progress {
    height: 4px;
    border-radius: 2px;
    background: var(--surface-3);
    overflow: hidden;
  }
  .progress span {
    display: block;
    height: 100%;
    border-radius: 2px;
    background: linear-gradient(90deg, var(--accent-strong), var(--accent));
    transition: width calc(var(--m-view) * 2) cubic-bezier(0.3, 0.8, 0.3, 1);
  }

  /* Pages share one grid cell so the leaving and the arriving step overlap while they cross-fade. */
  .body {
    display: grid;
    min-height: 330px;
  }
  .page {
    grid-area: 1 / 1;
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
  }
  h2 {
    margin: 0;
    font-size: 25px;
    font-weight: 600;
    letter-spacing: -0.01em;
  }
  .lead {
    margin: 0;
    color: var(--text-2);
    line-height: 1.55;
  }
  .field-label {
    font-size: 12px;
    letter-spacing: 0.04em;
    color: var(--text-2);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .secret {
    display: flex;
    gap: 6px;
    align-items: center;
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
    padding-top: 4px;
  }
  .big {
    height: 40px;
    padding: 0 22px;
    border-radius: 20px;
    font-weight: 500;
    transition:
      background-color var(--m-micro) ease-out,
      box-shadow var(--m-view) ease-out,
      opacity var(--m-micro) ease-out;
  }
  .big.primary:not(:disabled) {
    box-shadow: 0 6px 22px -8px var(--accent);
  }

  /* Welcome */
  .points {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 6px 0 0;
    padding: 0;
    list-style: none;
  }
  .points li {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .dot,
  .tick {
    display: inline-grid;
    place-items: center;
    flex: none;
    border-radius: 50%;
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .dot {
    width: 30px;
    height: 30px;
  }

  /* Location */
  .path {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: var(--surface-2);
  }
  .path code {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
  }
  .checks {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 4px 0 0;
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
    width: 22px;
    height: 22px;
    color: var(--success);
    background: color-mix(in srgb, var(--success) 16%, transparent);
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
    padding: 14px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: color-mix(in srgb, var(--surface-2) 70%, transparent);
  }
  .zone small {
    color: var(--text-2);
    line-height: 1.4;
  }
  .zone-icon {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 11px;
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  .zone.private .zone-icon {
    color: var(--kind-note-text);
    background: color-mix(in srgb, var(--kind-note) 18%, transparent);
  }
  .zone.hidden .zone-icon {
    color: var(--kind-audio-text);
    background: color-mix(in srgb, var(--kind-audio) 18%, transparent);
  }

  /* Master */
  .mismatch {
    margin: -6px 0 0;
    color: var(--danger);
    font-size: 13px;
  }
  .warning {
    display: flex;
    gap: 14px;
    padding: 14px 16px;
    border: 1px solid color-mix(in srgb, var(--danger) 60%, var(--border));
    border-radius: var(--radius-m);
    background: color-mix(in srgb, var(--danger) 11%, var(--surface-1));
  }
  .warning strong {
    color: var(--danger);
  }
  .warning p {
    margin: 4px 0 0;
    line-height: 1.5;
    font-size: 13.5px;
  }
  .warn-icon {
    color: var(--danger);
    margin-top: 1px;
  }
  .consent {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    cursor: pointer;
    line-height: 1.4;
  }
  .consent input {
    margin-top: 3px;
    width: 16px;
    height: 16px;
    accent-color: var(--accent);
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
    padding: 2px 4px 0;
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
    background: color-mix(in srgb, var(--surface-2) 60%, transparent);
    font-size: 13.5px;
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
    font-size: 12.5px;
  }
  .final-warning {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    margin: 0;
    color: var(--warning);
    font-size: 13.5px;
    line-height: 1.45;
  }

  /* Creating */
  .making {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 18px;
    padding-top: 26px;
    text-align: center;
  }
  .orbit {
    display: grid;
    place-items: center;
    width: 96px;
    height: 96px;
    border-radius: 50%;
    border: 1px solid color-mix(in srgb, var(--accent) 40%, var(--border));
    box-shadow: 0 0 46px -8px color-mix(in srgb, var(--accent) 60%, transparent);
  }
  :global([data-motion='full']) .orbit {
    animation: breathe 3.2s ease-in-out infinite;
  }
  @keyframes breathe {
    50% {
      transform: scale(1.06);
      box-shadow: 0 0 62px -6px color-mix(in srgb, var(--accent) 70%, transparent);
    }
  }
  .bar {
    width: 100%;
    height: 6px;
    border-radius: 3px;
    background: var(--surface-3);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    border-radius: 3px;
    background: linear-gradient(90deg, var(--accent-strong), var(--accent));
    transition: width 120ms linear;
  }

  /* Done */
  .done {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
    padding-top: 22px;
    text-align: center;
  }
  .seal {
    width: 84px;
    height: 84px;
    fill: color-mix(in srgb, var(--success) 14%, transparent);
    stroke: var(--success);
    stroke-width: 2.4;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .seal path {
    fill: none;
    stroke-dasharray: 40;
    stroke-dashoffset: 0;
  }
  :global([data-motion='full']) .seal circle {
    stroke-dasharray: 145;
    animation: ring 700ms cubic-bezier(0.3, 0.8, 0.3, 1) both;
  }
  :global([data-motion='full']) .seal path {
    animation: draw 520ms 380ms cubic-bezier(0.3, 0.8, 0.3, 1) both;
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
    height: 34px;
    padding: 0 16px;
    border: 1px solid var(--border);
    border-radius: 17px;
    background: var(--surface-2);
    transition:
      border-color var(--m-micro) ease-out,
      background-color var(--m-micro) ease-out;
  }
  .chip.on {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 16%, var(--surface-2));
  }
  .themes {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(38px, 1fr));
    gap: 10px;
  }
  .theme {
    padding: 3px;
    border: 2px solid transparent;
    border-radius: 12px;
    background: none;
    transition:
      border-color var(--m-micro) ease-out,
      transform var(--m-micro) ease-out;
  }
  .swatch {
    display: block;
    height: 28px;
    border-radius: 8px;
    border: 1px solid var(--border);
  }
  .theme.on {
    border-color: var(--accent);
  }
  :global([data-motion='full']) .theme:hover {
    transform: translateY(-2px);
  }

  /* The welcome list, the checks and the zones rise in one after the other. */
  :global([data-motion='full']) .points li,
  :global([data-motion='full']) .checks li,
  :global([data-motion='full']) .zone {
    animation: rise 420ms cubic-bezier(0.3, 0.8, 0.3, 1) both;
    animation-delay: calc(160ms + var(--i, 0) * 90ms);
  }
  :global([data-motion='full']) .points li:nth-child(2) {
    --i: 1;
  }
  :global([data-motion='full']) .points li:nth-child(3) {
    --i: 2;
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(10px);
    }
  }

  @media (max-width: 560px) {
    .card {
      padding: 22px 20px 20px;
    }
    .zones {
      grid-template-columns: 1fr;
    }
  }
</style>
