<script lang="ts">
  /**
   * Ctrl+K palette: the main way to move around in the command layout.
   * One box finds folders (by name or path), tags of the current folder and
   * actions. Arrow keys pick, Enter runs, Escape closes (WAI-ARIA combobox).
   */
  import { onDestroy, onMount } from 'svelte';
  import { recent } from './recent.svelte';
  import Icon, { type IconName } from '../../components/Icon.svelte';
  import { api } from '../../lib/api';
  import type { FolderNode, TagCount } from '../../lib/api/types';
  import { t } from '../../lib/i18n/index.svelte';
  import { library, ROOT_ID } from '../../lib/state/library.svelte';
  import { SORT_KEYS, VIEW_MODES, view } from '../../lib/state/view.svelte';
  import { mRise } from '../../lib/motion/transitions';

  let {
    onClose,
    onOpenSettings,
    onUnlockAll,
  }: { onClose: () => void; onOpenSettings: () => void; onUnlockAll: () => void } = $props();

  type Group = 'recent' | 'folders' | 'tags' | 'actions';
  interface Entry {
    key: string;
    group: Group;
    label: string;
    detail?: string;
    icon: IconName;
    locked?: boolean;
    run: () => void;
  }

  const LIMITS: Record<Group, number> = { recent: 6, folders: 30, tags: 10, actions: 20 };

  let query = $state('');
  let active = $state(0);
  let tags = $state<TagCount[]>([]);
  let input = $state<HTMLInputElement>();
  let dialog = $state<HTMLDivElement>();
  let returnTo: Element | null = null;

  onMount(() => {
    returnTo = document.activeElement;
    input?.focus();
    api.listTags(library.currentId).then((list) => (tags = list), () => (tags = []));
  });

  // Give focus back unless something else (a new palette, a dialog) took it.
  onDestroy(() => {
    const now = document.activeElement;
    const stale = now === document.body || (dialog?.contains(now) ?? false);
    if (stale && returnTo instanceof HTMLElement) returnTo.focus();
  });

  function label(node: FolderNode): string {
    return node.zoneRoot ? t(`zone.${node.zone}`) : node.name;
  }

  function go(id: string): void {
    library.navigate(id);
  }

  /** Every folder with the path above it, in tree order. */
  const folders = $derived.by(() => {
    const out: Entry[] = [];
    const walk = (nodes: FolderNode[], trail: string[]) => {
      for (const node of nodes) {
        out.push({
          key: `f-${node.id}`,
          group: 'folders',
          label: label(node),
          detail: trail.join(' / '),
          icon: node.zoneRoot && node.zone === 'hidden' ? 'hidden' : 'folder',
          locked: node.locked,
          run: () => go(node.id),
        });
        walk(node.children, [...trail, label(node)]);
      }
    };
    walk(library.tree, []);
    return out;
  });

  const actions = $derived.by(() => {
    const out: Entry[] = [];
    const add = (key: string, text: string, icon: IconName, run: () => void) =>
      out.push({ key, group: 'actions', label: text, icon, run });
    if (library.currentId !== ROOT_ID) {
      const parent = library.path.at(-2);
      add('up', t('command.up'), 'up', () => go(parent?.id ?? ROOT_ID));
    }
    add('lock', t('header.lockAll'), 'shield', () => void library.lockAll());
    add('master', t('master.unlockAll'), 'key', onUnlockAll);
    add('settings', t('settings.open'), 'gear', onOpenSettings);
    for (const mode of VIEW_MODES) {
      add(`v-${mode}`, t('command.view', { mode: t(`view.mode.${mode}`) }), mode, () =>
        view.setMode(mode),
      );
    }
    for (const key of SORT_KEYS) {
      add(`s-${key}`, t('command.sort', { sort: t(`view.sort.${key}`) }), 'sort', () =>
        view.setSort(key),
      );
    }
    return out;
  });

  const tagEntries = $derived(
    tags.flatMap((x): Entry[] => [
      {
        key: `t-${x.tag}`,
        group: 'tags',
        label: t('command.tag', { tag: x.tag }),
        detail: String(x.count),
        icon: 'tag',
        run: () => library.addTag(x.tag),
      },
      {
        key: `x-${x.tag}`,
        group: 'tags',
        label: t('command.tagExclude', { tag: x.tag }),
        icon: 'tag',
        run: () => library.addTag(x.tag, true),
      },
    ]),
  );

  function matches(entry: Entry, words: string[]): boolean {
    const hay = `${entry.label} ${entry.detail ?? ''}`.toLowerCase();
    return words.every((w) => hay.includes(w));
  }

  /** Name hits beat path-only hits; a name that starts with the query wins. */
  function rank(entry: Entry, words: string[]): number {
    const name = entry.label.toLowerCase();
    if (!words.every((w) => name.includes(w))) return 0;
    return name.startsWith(words[0]) ? 2 : 1;
  }

  const results = $derived.by(() => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    const groups: [Group, Entry[]][] = [];
    if (words.length === 0) {
      const recentEntries = recent.ids
        .filter((id) => id !== library.currentId)
        .map((id) => folders.find((f) => f.key === `f-${id}`))
        .filter((f): f is Entry => f !== undefined)
        .map((f) => ({ ...f, key: `r-${f.key}`, group: 'recent' as const }));
      groups.push(['recent', recentEntries], ['actions', actions]);
    } else {
      groups.push(
        [
          'folders',
          folders
            .filter((e) => matches(e, words))
            .sort((a, b) => rank(b, words) - rank(a, words)),
        ],
        ['tags', tagEntries.filter((e) => matches(e, words))],
        ['actions', actions.filter((e) => matches(e, words))],
      );
    }
    return groups
      .map(([group, list]) => [group, list.slice(0, LIMITS[group])] as [Group, Entry[]])
      .filter(([, list]) => list.length > 0);
  });

  const flat = $derived(results.flatMap(([, list]) => list));

  $effect(() => {
    void query;
    active = 0;
  });

  function run(entry: Entry | undefined): void {
    if (!entry) return;
    onClose();
    entry.run();
  }

  function onKeydown(event: KeyboardEvent): void {
    if (event.key === 'ArrowDown') active = Math.min(flat.length - 1, active + 1);
    else if (event.key === 'ArrowUp') active = Math.max(0, active - 1);
    else if (event.key === 'Enter') run(flat[active]);
    else if (event.key === 'Escape') onClose();
    else return;
    event.preventDefault();
    event.stopPropagation();
    document.getElementById(`cmd-${active}`)?.scrollIntoView({ block: 'nearest' });
  }
</script>

<div class="backdrop" role="presentation" onclick={onClose}></div>
<div bind:this={dialog} class="palette" role="dialog" aria-modal="true" aria-label={t('command.label')} transition:mRise>
  <div class="field">
    <Icon name="search" />
    <input
      bind:this={input}
      bind:value={query}
      type="text"
      role="combobox"
      autocomplete="off"
      spellcheck="false"
      aria-expanded="true"
      aria-controls="cmd-list"
      aria-activedescendant={flat.length > 0 ? `cmd-${active}` : undefined}
      placeholder={t('command.placeholder')}
      onkeydown={onKeydown}
    />
    <kbd>Esc</kbd>
  </div>
  <div id="cmd-list" class="results" role="listbox" aria-label={t('command.label')}>
    {#if flat.length === 0}
      <p class="none">{t('command.noResults')}</p>
    {/if}
    {#each results as [group, list] (group)}
      {const offset = $derived(flat.indexOf(list[0]))}
      <div class="group" role="group" aria-label={t(`command.group.${group}`)}>
        <p class="heading" aria-hidden="true">{t(`command.group.${group}`)}</p>
        {#each list as entry, i (entry.key)}
          <!-- svelte-ignore a11y_click_events_have_key_events (the input handles keys) -->
          <div
            id={`cmd-${offset + i}`}
            class={['option', { active: active === offset + i }]}
            role="option"
            tabindex="-1"
            aria-selected={active === offset + i}
            onclick={() => run(entry)}
            onmousemove={() => (active = offset + i)}
          >
            <Icon name={entry.locked ? 'lock' : entry.icon} size={16} />
            <span class="label">{entry.label}</span>
            {#if entry.detail}<span class="detail">{entry.detail}</span>{/if}
          </div>
        {/each}
      </div>
    {/each}
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 70;
    background: rgb(0 0 0 / 0.45);
  }
  .palette {
    position: fixed;
    top: 12vh;
    left: 0;
    right: 0;
    z-index: 71;
    display: flex;
    flex-direction: column;
    width: min(640px, calc(100vw - 24px));
    max-height: 70vh;
    margin-inline: auto;
    background: var(--surface-1);
    border: 1px solid var(--border);
    border-radius: var(--radius-l);
    box-shadow: 0 24px 64px rgb(0 0 0 / 0.5);
    overflow: hidden;
  }
  .field {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 14px;
    border-bottom: 1px solid var(--border);
    color: var(--text-3);
  }
  input {
    flex: 1;
    height: 52px;
    border: 0;
    background: none;
    color: var(--text);
    font: inherit;
    font-size: 16px;
    outline: none;
  }
  kbd {
    padding: 2px 6px;
    border: 1px solid var(--border);
    border-radius: 4px;
    font-size: 11px;
  }
  .results {
    overflow: auto;
    padding: 6px;
  }
  .heading {
    margin: 8px 10px 4px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--text-3);
  }
  .option {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border-radius: var(--radius-s);
    color: var(--text-2);
    cursor: pointer;
  }
  .option.active {
    background: var(--surface-3);
    color: var(--text);
  }
  .label {
    white-space: nowrap;
  }
  .detail {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: right;
    font-size: 12px;
    color: var(--text-3);
  }
  .none {
    margin: 16px;
    color: var(--text-3);
  }
</style>
