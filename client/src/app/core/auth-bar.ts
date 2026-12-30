// Global auth bar, rendered once in the root shell (app.html) — docs/009 (e): login status
// is visible on every page. Format (user decision 2026-12-30):
//   logged in:   Prihlásený: {username} (konto - odhlásiť sa | {type} | {roles})
//   logged out:  Neprihlásený (prihlásiť sa)
// The login form itself lives on the dedicated /login page; /logout is a route that calls
// POST /api/logout and redirects to /login. Session = signed nivam_session cookie.
import { Component, inject, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { firstValueFrom } from 'rxjs';
import type { MeResponse } from './api.models';
import { ApiService } from './api.service';
import { isAdmin, roleText, typeLabel } from './pure';

@Component({
  selector: 'app-auth-bar',
  imports: [RouterLink],
  templateUrl: './auth-bar.html',
  styleUrl: './auth-bar.css',
})
export class AuthBar {
  private readonly api = inject(ApiService);

  protected readonly me = signal<MeResponse | null>(null);
  protected readonly typeLabel = typeLabel;
  protected readonly roleText = roleText;
  protected readonly isAdmin = isAdmin;

  constructor() {
    void this.load();
  }

  private async load(): Promise<void> {
    try {
      this.me.set(await firstValueFrom(this.api.me()));
    } catch {
      this.me.set(null); // 401 → logged out
    }
  }
}
