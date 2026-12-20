import { MockApi } from './mock-api';
import type { LibraryApi } from './types';

/** The only API instance the UI talks to. Swap for the HTTP client later. */
export const api: LibraryApi = new MockApi();
