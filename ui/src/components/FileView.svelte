<script lang="ts">
  /** What the viewer shows for a file of a kind the app does not open: its name, and that it cannot be shown. */
  import type { Item } from '../lib/api/types';
  import { formatSize } from '../lib/format';
  import { t } from '../lib/i18n/index.svelte';
  import Icon from './Icon.svelte';

  let { item }: { item: Item } = $props();
</script>

<div class="file">
  <Icon name="file" size={72} />
  <strong>{item.name}</strong>
  <p>{t('viewer.unknownType')}</p>
  <small>{formatSize(item.size)}</small>
</div>

<style>
  .file {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    height: 100%;
    padding: 24px;
    color: var(--text-2);
    text-align: center;
  }
  strong {
    max-width: 60ch;
    color: var(--text);
    overflow-wrap: anywhere;
  }
  p {
    margin: 0;
  }
</style>
