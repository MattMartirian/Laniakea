<script lang="ts">
  /** Change the master password, and give a protected zone its own password or take it away. */
  import { tick } from 'svelte';
  import { api } from '../lib/api';
  import { t } from '../lib/i18n/index.svelte';
  import { passwordStrength } from '../lib/password-strength';
  import { library } from '../lib/state/library.svelte';
  import { toasts } from '../lib/state/toasts.svelte';
  import ErrorText from './ErrorText.svelte';
  import Select from './Select.svelte';
  import type { ZoneKind } from '../lib/api/types';

  type Target = 'master' | 'private' | 'hidden';

  /** Hidden is never listed until it is open: its existence is not shown without its password. */
  const hiddenOpen = $derived(library.tree.some((z) => z.zone === 'hidden' && !z.locked));
  const targets = $derived<Target[]>(['master', 'private', ...(hiddenOpen ? (['hidden'] as const) : [])]);

  let target = $state<Target>('master');
  let current = $state('');
  let next = $state('');
  let confirm = $state('');
  let error = $state('');
  let busy = $state(false);

  const strength = $derived(next === '' ? null : passwordStrength(next));
  const isMaster = $derived(target === 'master');

  $effect(() => {
    if (!targets.includes(target)) target = 'master';
  });

  function label(kind: Target): string {
    return kind === 'master' ? t('password.targetMaster') : t(`zone.${kind as ZoneKind}`);
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    error = '';
    // The same mistake twice in a row shows as a new one.
    await tick();
    if (next !== confirm) {
      error = t('master.mismatch');
      return;
    }
    if (isMaster && next === '') return;
    busy = true;
    const message = isMaster ? t('password.masterChanged') : next === '' ? t('password.zoneCleared') : t('password.zoneChanged');
    const ok = isMaster
      ? await api.changeMasterPassword(current, next)
      : await api.changeZonePassword(target as 'private' | 'hidden', current, next === '' ? null : next);
    busy = false;
    current = '';
    if (!ok) {
      error = t('unlock.wrong');
      return;
    }
    next = '';
    confirm = '';
    toasts.show(message);
  }
</script>

<section class="section" aria-labelledby="password-settings">
  <h3 id="password-settings">{t('password.title')}</h3>
  <p class="hint">{t('password.explain')}</p>

  <form class="form" onsubmit={save}>
    <div class="pick">
      <span>{t('password.which')}</span>
      <Select
        label={t('password.which')}
        value={target}
        options={targets.map((kind) => ({ value: kind, label: label(kind) }))}
        disabled={busy}
        onchange={(v) => (target = v as Target)}
      />
    </div>
    <label>
      <span>{isMaster ? t('password.currentMaster') : t('password.currentZone')}</span>
      <input class="input" type="password" autocomplete="off" spellcheck="false" disabled={busy} bind:value={current} />
    </label>
    <label>
      <span>{isMaster ? t('master.new') : t('password.newOwn')}</span>
      <input
        class="input"
        type="password"
        autocomplete="new-password"
        spellcheck="false"
        disabled={busy}
        aria-describedby="password-strength"
        bind:value={next}
      />
    </label>
    {#if !isMaster}<small class="hint">{t('password.newOwn.hint')}</small>{/if}
    <p id="password-strength" class={['strength', strength]} aria-live="polite">
      {#if strength}
        <span class="bar"><span></span></span>
        {t(`master.strength.${strength}`)}
      {/if}
    </p>
    <label>
      <span>{t('master.confirm')}</span>
      <input class="input" type="password" autocomplete="new-password" spellcheck="false" disabled={busy} bind:value={confirm} />
    </label>
    <ErrorText text={error} reserve />
    <button class="btn primary" type="submit" disabled={busy || current === '' || (isMaster && next === '')}>
      {t('password.save')}
    </button>
  </form>
</section>

<style>
  h3 {
    margin: 0 0 4px;
    font-size: 15px;
  }
  .hint {
    margin: 0 0 10px;
    color: var(--text-2);
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: 6px;
    align-items: flex-start;
  }
  label,
  .pick {
    display: flex;
    flex-direction: column;
    gap: 4px;
    width: 100%;
  }
  .strength {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 1.4em;
    margin: 0;
    font-size: 12px;
  }
  .bar {
    width: 90px;
    height: 6px;
    border-radius: 3px;
    background: var(--surface-3);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    transition: width var(--m-micro) ease-out;
  }
  .weak {
    color: var(--danger);
  }
  .weak .bar span {
    width: 33%;
    background: var(--danger);
  }
  .fair {
    color: var(--warning);
  }
  .fair .bar span {
    width: 66%;
    background: var(--warning);
  }
  .strong {
    color: var(--text-2);
  }
  .strong .bar span {
    width: 100%;
    background: var(--accent);
  }
</style>
