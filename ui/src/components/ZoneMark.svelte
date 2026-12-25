<script lang="ts">
  /** A small icon that says which zone something belongs to: the folder of Public, the padlock of Private, the crossed eye of Hidden. */
  import Icon from './Icon.svelte';
  import type { ZoneKind } from '../lib/api/types';
  import { t } from '../lib/i18n/index.svelte';

  let { zone, size = 11 }: { zone: ZoneKind; size?: number } = $props();

  const ICONS = { public: 'folder', private: 'lock', hidden: 'hidden' } as const;
</script>

<span class="mark" title={t(`zone.${zone}`)} role="img" aria-label={t(`zone.${zone}`)}>
  <Icon name={ICONS[zone]} {size} />
</span>

<style>
  .mark {
    display: inline-flex;
    color: var(--text-3);
  }
</style>
