/** The context menus of the list, and what the keyboard does to the selection or the focused entry. */
import { api } from '../api';
import type { FolderNode, ZoneKind } from '../api/types';
import { deleteFolder, deleteItems, editItemTitle, itemLabel } from '../library-actions';
import { folderMenu, type MenuContext, type SelectionTarget, type SelectionTools } from '../menu-actions';
import { contextMenu, wantsNativeMenu } from '../state/contextmenu.svelte';
import { library } from '../state/library.svelte';
import { selection } from '../state/selection.svelte';
import { guardOf } from '../zones';
import type { ListModel } from './model.svelte';

export function listMenus(list: ListModel) {
  async function selectAll(): Promise<void> {
    selection.replace(await api.listItemIds(list.query));
  }

  /**
   * The ways to pick items in bulk, for the selection menu. They work on ids from the service, so the folder
   * and the page count in full without every item having to be loaded or drawn.
   */
  async function selectionTools(subject?: number): Promise<SelectionTools> {
    const all = await api.listItemIds(list.query);
    const group = (ids: string[]): SelectionTarget => {
      const on = ids.length > 0 && ids.every((id) => selection.ids.has(id));
      return { on, run: () => selection.setMany(ids, !on) };
    };
    const slice = (from: number, to: number): string[] => all.slice(Math.max(0, from), Math.max(0, to));
    const id = subject === undefined ? undefined : list.idAt(subject);
    return {
      subject: id === undefined || subject === undefined ? undefined : { on: selection.ids.has(id), run: () => list.toggle(subject) },
      visible: group(slice(list.itemIndex(list.seen.start), list.itemIndex(list.seen.end))),
      page: group(slice(list.itemIndex(0), list.itemIndex(list.count))),
      folder: group(all),
    };
  }

  function folderContext(folder: FolderNode): MenuContext {
    return folderMenu(folder, () => library.navigate(folder.id));
  }

  function zoneAt(index: number): ZoneKind {
    const item = list.itemAt(index);
    return item ? guardOf(item) : list.zone;
  }

  function itemContext(index: number, tools: SelectionTools): MenuContext {
    const id = list.idAt(index);
    const inSelection = id !== undefined && selection.ids.has(id);
    const single = !inSelection || selection.size === 1;
    const item = list.itemAt(index);
    return {
      zone: inSelection ? list.selectionZone : zoneAt(index),
      count: inSelection ? selection.size : 1,
      itemIds: () => (inSelection ? [...selection.ids] : id ? [id] : []),
      itemName: single && item ? itemLabel(item) : undefined,
      itemFile: item?.name,
      itemId: single ? id : undefined,
      item: single ? item : undefined,
      open: () => list.open(index),
      toggleSelect: () => list.toggle(index),
      selection: tools,
    };
  }

  /** F2: edit the title of the one selected item, or else the focused one. */
  function retitleFocused(): void {
    const target =
      selection.size === 1
        ? list.loaded.find((item) => item?.id === [...selection.ids][0])
        : (() => {
            const data = list.entry(list.active);
            return data.type === 'item' ? data.item : undefined;
          })();
    if (target && !target.locked) editItemTitle(target.id, target.title, target.name);
  }

  /** The delete button of the selection bar: what is selected, named when it is one item. */
  function deleteSelection(): void {
    const ids = [...selection.ids];
    const only = ids.length === 1 ? list.loaded.find((item) => item?.id === ids[0]) : undefined;
    deleteItems(ids, only && itemLabel(only));
  }

  /** Delete key: the selection, or else the focused item or folder. */
  function deleteFocused(): void {
    if (selection.size > 0) return deleteSelection();
    const data = list.entry(list.active);
    if (data.type === 'item') deleteItems([data.item.id], itemLabel(data.item));
    else if (data.type === 'folder') deleteFolder(data.folder);
  }

  function backgroundContext(tools: SelectionTools): MenuContext {
    return {
      selection: tools,
      zone: list.zone,
      folder: library.current,
      viewId: library.currentId,
      selectAll: () => void selectAll(),
      refresh: () => void library.refresh(),
    };
  }

  function openEntryMenu(index: number, x: number, y: number): void {
    const data = list.entry(index);
    if (data.type === 'folder') contextMenu.open(x, y, 'folder', folderContext(data.folder));
    else if (data.type === 'item') {
      void selectionTools(index).then((tools) => contextMenu.open(x, y, 'item', itemContext(index, tools)));
    }
  }

  function onEntryContext(event: MouseEvent, index: number): void {
    event.preventDefault();
    list.active = index;
    openEntryMenu(index, event.clientX, event.clientY);
  }

  function onMenu(index: number, anchor: HTMLElement): void {
    list.active = index;
    const rect = anchor.getBoundingClientRect();
    openEntryMenu(index, rect.left, rect.bottom + 4);
  }

  function openActiveMenu(): void {
    const el = document.getElementById(`row-${list.active}`);
    if (!el) return;
    const rect = el.getBoundingClientRect();
    openEntryMenu(list.active, rect.left + 24, rect.top + Math.min(rect.height, 48));
  }

  function onBackgroundContext(event: MouseEvent): void {
    if (event.defaultPrevented || wantsNativeMenu(event.target)) return;
    event.preventDefault();
    const [x, y] = [event.clientX, event.clientY];
    void selectionTools().then((tools) => contextMenu.open(x, y, 'background', backgroundContext(tools)));
  }

  return { selectAll, folderContext, retitleFocused, deleteSelection, deleteFocused, onEntryContext, onMenu, openActiveMenu, onBackgroundContext };
}
