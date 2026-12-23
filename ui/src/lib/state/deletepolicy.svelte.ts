import { api } from '../api';
import type { DeletePolicy, ZoneKind } from '../api/types';

/**
 * Which zones delete for good instead of using the trash. The service keeps the setting and applies it
 * itself, so no view can get around it; this only mirrors it, to word the confirmation and to draw the
 * switches in Settings.
 */
class DeletePolicyState {
  policy = $state<DeletePolicy>({ public: false, private: false, hidden: false });

  async load(): Promise<void> {
    this.policy = await api.deletePolicy();
  }

  async set(zone: ZoneKind, on: boolean): Promise<void> {
    this.policy = { ...this.policy, [zone]: on };
    try {
      await api.setDeletePolicy(zone, on);
    } finally {
      await this.load();
    }
  }

  /** Whether a delete in `zone` is final. With no zone (the root lists several), whether it might be. */
  forever(zone: ZoneKind | null): boolean {
    return zone ? this.policy[zone] : Object.values(this.policy).some(Boolean);
  }
}

export const deletePolicy = new DeletePolicyState();
