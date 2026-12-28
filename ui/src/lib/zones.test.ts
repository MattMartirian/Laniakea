import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { FolderNode } from './api/types.ts';
import { guardOf, holdsProtected, vaultId, visibility } from './zones.ts';

function folder(over: Partial<FolderNode>): FolderNode {
  return { id: 'f', name: 'f', zone: 'public', zoneRoot: false, sealed: false, vault: false, nameHidden: false, locked: false, children: [], ...over };
}

test('what a folder with a password holds is treated as protected, even in Public', () => {
  assert.equal(guardOf({ zone: 'public', sealed: false }), 'public');
  assert.equal(guardOf({ zone: 'public', sealed: true }), 'private');
  assert.equal(guardOf({ zone: 'hidden', sealed: true }), 'hidden');
});

test('an open folder with a password is found under the ones around it, and a locked one does not count', () => {
  const vault = folder({ sealed: true, vault: true });
  assert.equal(holdsProtected([folder({ children: [folder({})] })]), false);
  assert.equal(holdsProtected([folder({ children: [folder({ children: [vault] })] })]), true);
  assert.equal(holdsProtected([folder({ children: [{ ...vault, locked: true }] })]), false);
  assert.equal(holdsProtected([folder({ children: [folder({ openFiles: true })] })]), true);
});

test('leaving a folder with a password always makes things more visible', () => {
  assert.ok(visibility('vault:0a') < visibility('hidden'));
  assert.ok(visibility('hidden') < visibility('private'));
  assert.ok(visibility('private') < visibility('public'));
  assert.equal(vaultId('vault:0a'), '0a');
  assert.equal(vaultId('public'), null);
});
