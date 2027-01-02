import { mount } from 'svelte';
import App from './App.svelte';
import { holdWhileFlying } from './lib/thumb-queue';
import { storedTheme } from './lib/state/settings.svelte';
import { applyTheme } from './lib/themes';

// Before anything is drawn, so the first paint already has the right colours.
applyTheme(storedTheme());
holdWhileFlying();

const target = document.getElementById('app');
if (!target) throw new Error('Missing #app element');

export default mount(App, { target });
