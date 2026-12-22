// Lets .ts files import .svelte components. Types inside .svelte files are
// still checked by svelte-check; this only covers the import boundary.
declare module '*.svelte' {
  import type { Component } from 'svelte';
  const component: Component<Record<string, unknown>>;
  export default component;
}
declare const __APP_VERSION__: string;
/** Build-time switch for every devtool; see src/lib/devtools/index.ts. */
declare const __DEVTOOLS__: boolean;
