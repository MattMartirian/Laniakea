<script lang="ts">
  /** A bar and a sentence about how guessable a password is. Guidance only: weak passwords are accepted. */
  import { t } from '../lib/i18n/index.svelte';
  import { passwordStrength } from '../lib/password-strength';

  let { password, id }: { password: string; id?: string } = $props();

  const strength = $derived(password === '' ? null : passwordStrength(password));
</script>

<p {id} class={['strength', strength]} aria-live="polite">
  {#if strength}
    <span class="bar"><span></span></span>
    {t(`master.strength.${strength}`)}
  {/if}
</p>

<style>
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
    transition:
      width var(--m-view) ease-out,
      background-color var(--m-view) ease-out;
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
