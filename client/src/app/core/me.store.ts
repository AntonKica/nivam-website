// Shared /api/me state (docs/010): the global auth bar lives in the root shell and is
// created once per page load, while /account edits the profile — both read this store,
// so a username/contact change is visible in the auth bar immediately after saving.
import { Injectable, inject, signal } from '@angular/core';
import { firstValueFrom } from 'rxjs';
import type { MeResponse } from './api.models';
import { ApiService } from './api.service';

@Injectable({ providedIn: 'root' })
export class MeStore {
  private readonly api = inject(ApiService);

  readonly me = signal<MeResponse | null>(null);

  async reload(): Promise<void> {
    try {
      this.me.set(await firstValueFrom(this.api.me()));
    } catch {
      this.me.set(null); // 401 → logged out
    }
  }
}
