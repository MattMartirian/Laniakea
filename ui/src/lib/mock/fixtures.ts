/**
 * Mock library used until the Rust service exists. Names are neutral
 * placeholders. Passwords below are TEST VALUES for the mock only.
 */
import type { ZoneKind } from '../api/types';

export interface FolderSpec {
  name: string;
  count: number;
  /** Test password for a folder that has its own lock. */
  password?: string;
  children?: FolderSpec[];
}

export const MOCK_PASSWORDS = {
  private: 'private',
  hidden: 'hidden',
} as const;

/** Big enough to prove the list is virtualized (GDD P2, load test target). */
export const STRESS_COUNT = 100_000;

const DEFAULT_ZONES: Record<ZoneKind, FolderSpec[]> = {
  public: [
    { name: 'Inbox', count: 15 },
    {
      name: 'Projects',
      count: 4,
      children: [
        { name: 'Project A', count: 14 },
        { name: 'Project B', count: 29 },
        { name: 'Photos', count: 150 },
        { name: 'Screenshots', count: 210 },
        {
          name: 'Archive',
          count: 0,
          children: [
            { name: 'Folder 1', count: 9 },
            { name: 'Folder 2', count: 64 },
            { name: 'Folder 3', count: 41 },
            {
              name: 'Nested',
              count: 1,
              children: [
                { name: 'Deep A', count: 5 },
                { name: 'Deep B', count: 3 },
              ],
            },
          ],
        },
      ],
    },
    { name: 'Notes', count: 4 },
    { name: 'Stress test', count: STRESS_COUNT },
  ],
  private: [
    { name: 'Documents', count: 48 },
    { name: 'Photos', count: 57, children: [{ name: '2025', count: 112 }] },
    { name: 'Vault', count: 11, password: 'vault' },
  ],
  hidden: [
    { name: 'Notes', count: 26 },
    { name: 'Archive', count: 73 },
  ],
};

const DEFAULT_TAG_POOL = [
  'sample',
  'draft',
  'review',
  'favorite',
  'archived',
  'todo',
  'color:red',
  'color:green',
  'color:blue',
  'size:small',
  'size:large',
  'type:photo',
  'type:scan',
  'project:alpha',
  'project:beta',
  'source:web',
  'source:camera',
  'meta:high_res',
  'meta:animated',
] as const;

/** Words combined into item titles, such as "Quiet Blue Study". */
const DEFAULT_TITLE_WORDS = [
  'quiet', 'blue', 'study', 'morning', 'draft', 'sample', 'north', 'paper',
  'light', 'grid', 'harbor', 'field', 'notes', 'shape', 'stone', 'river',
  'plan', 'sketch', 'window', 'garden', 'still', 'tone', 'line', 'small',
];

/** Sites for links; reserved example domains only. */
export const SOURCES = ['example.com', 'example.org', 'example.net'] as const;

/**
 * Optional personal data in ui/local-test-data/fixtures.ts (git-ignored).
 * When that file exists it replaces the folders and tags above, so realistic
 * names can be tested without ever being committed.
 */
interface LocalFixtures {
  ZONES?: Record<ZoneKind, FolderSpec[]>;
  TAG_POOL?: readonly string[];
  TITLE_WORDS?: readonly string[];
}
const local = Object.values(
  import.meta.glob<LocalFixtures>('../../../local-test-data/fixtures.ts', { eager: true }),
)[0];

export const ZONES: Record<ZoneKind, FolderSpec[]> = local?.ZONES ?? DEFAULT_ZONES;
export const TAG_POOL: readonly string[] = local?.TAG_POOL ?? DEFAULT_TAG_POOL;
export const TITLE_WORDS: readonly string[] = local?.TITLE_WORDS ?? DEFAULT_TITLE_WORDS;
