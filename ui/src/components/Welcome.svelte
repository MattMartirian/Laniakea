<script lang="ts">
  /** The home screen: shown at start and from the sidebar logo. */
  import Icon from './Icon.svelte';
  import Logo from './Logo.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { library, ROOT_ID } from '../lib/state/library.svelte';
</script>

<section class="welcome" aria-labelledby="welcome-title">
  <Logo size={72} />
  <h1 id="welcome-title">{t('welcome.title')}</h1>
  <p class="lead">{t('welcome.lead')}</p>
  <ul>
    <li><Icon name="shield" size={18} /><span>{t('welcome.local')}</span></li>
    <li><Icon name="lock" size={18} /><span>{t('welcome.private')}</span></li>
    <li><Icon name="folder" size={18} /><span>{t('welcome.start')}</span></li>
  </ul>
  <button class="btn primary" type="button" onclick={() => library.navigate(ROOT_ID)}>
    {t('welcome.browse')}
  </button>
</section>

<style>
  .welcome {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 16px;
    max-width: 560px;
    margin: auto;
    padding: 32px 24px;
    text-align: center;
  }
  h1 {
    margin: 8px 0 0;
    font-size: 30px;
    font-weight: 700;
  }
  .lead {
    margin: 0;
    font-size: 16px;
    color: var(--text-2);
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin: 8px 0;
    padding: 16px 18px;
    border: 1px solid var(--border);
    border-radius: var(--radius-m);
    background: var(--surface-1);
    list-style: none;
    text-align: left;
  }
  li {
    display: flex;
    gap: 12px;
    font-size: 14px;
    color: var(--text-2);
  }
  li :global(svg) {
    flex: none;
    margin-top: 1px;
    color: var(--accent);
  }
</style>
