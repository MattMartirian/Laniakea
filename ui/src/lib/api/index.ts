import { HttpApi } from './http-api';
import { MockApi } from './mock-api';
import type { LibraryApi } from './types';

/**
 * True when talking to the real service rather than the mock: in a build
 * (served by the Laniakea service) and in the desktop dev mode
 * (`npm run desktop`, Vite mode "desktop"). Plain `npm run dev` uses the mock.
 */
export const isLive = !import.meta.env.DEV || import.meta.env.MODE === 'desktop';

/** The only API instance the UI talks to. */
export const api: LibraryApi = isLive ? new HttpApi() : new MockApi();
