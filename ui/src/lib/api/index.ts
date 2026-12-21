import { HttpApi } from './http-api';
import { MockApi } from './mock-api';
import type { LibraryApi } from './types';

/**
 * The only API instance the UI talks to. `npm run dev` runs against the
 * in-memory mock; a build (served by the Laniakea service) uses the service.
 */
export const api: LibraryApi = import.meta.env.DEV ? new MockApi() : new HttpApi();

/** True when talking to the real service rather than the mock. */
export const isLive = !import.meta.env.DEV;
