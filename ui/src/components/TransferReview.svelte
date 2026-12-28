<script lang="ts">
  /** What the user has to know before an import or a move starts: the room it takes, and the files that cannot come. */
  import type { TransferCheck } from '../lib/api/types';
  import { formatSize } from '../lib/format';
  import { t } from '../lib/i18n/index.svelte';
  import { BIG_TRANSFER } from '../lib/library-actions';

  interface Props {
    check: TransferCheck;
    folder: string;
    /** What it is called when the rest goes without what cannot, and when it takes a lot of room. */
    leaveOut: string;
    big: string;
  }
  const { check, folder, leaveOut, big }: Props = $props();
</script>

<div role="status">
  {#if check.missing > 0}
    <p>{t('import.review.missing', { needed: formatSize(check.needed), missing: formatSize(check.missing) })}</p>
  {:else}
    {#if check.blockedCount > 0}
      <p>{t('import.review.blocked', { count: check.blockedCount, folder })}</p>
      <ul>
        {#each check.blocked as name, at (at)}<li>{name}</li>{/each}
        {#if check.blockedCount > check.blocked.length}
          <li class="more">{t('import.review.more', { count: check.blockedCount - check.blocked.length })}</li>
        {/if}
      </ul>
      <p>{leaveOut}</p>
    {/if}
    {#if check.needed > BIG_TRANSFER}
      <p>{big}</p>
    {/if}
  {/if}
</div>

<style>
  ul {
    max-height: 160px;
    margin: 8px 0;
    padding-left: 20px;
    overflow-y: auto;
    overflow-wrap: anywhere;
  }
  .more {
    color: var(--text-2);
  }
</style>
