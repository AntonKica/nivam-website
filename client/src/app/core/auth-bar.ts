// Global auth bar, rendered once in the root shell (app.html) — docs/009 (e): login status
// is visible on every page. Format (user decision 2026-12-30):
//   logged in:   Prihlásený: {username} (konto - odhlásiť sa | {type} | {roles})
//   logged out:  Neprihlásený (prihlásiť sa)
// The login form itself lives on the dedicated /login page; /logout is a route that calls
// POST /api/logout and redirects to /login. Session = signed nivam_session cookie.
import { Component, inject } from '@angular/core';
import { takeUntilDestroyed } from '@angular/core/rxjs-interop';
import { NavigationEnd, Router, RouterLink } from '@angular/router';
import { filter } from 'rxjs/operators';
import { MeStore } from './me.store';
import { roleText, typeLabel } from './pure';

@Component({
  selector: 'app-auth-bar',
  imports: [RouterLink],
  templateUrl: './auth-bar.html',
  styleUrl: './auth-bar.css',
})
export class AuthBar {
  private readonly meStore = inject(MeStore);

  // docs/010: shared with the /account page via MeStore — a username change saved there
  // shows here immediately.
  protected readonly me = this.meStore.me;
  protected readonly typeLabel = typeLabel;
  protected readonly roleText = roleText;

  constructor() {
    void this.meStore.reload();
    // This bar lives in the root component, so it is created once per page load —
    // /login and /logout change the session via router navigation WITHOUT recreating
    // it. Reload on every navigation end (docs/009 bugfix).
    inject(Router)
      .events.pipe(
        filter((e): e is NavigationEnd => e instanceof NavigationEnd),
        takeUntilDestroyed(),
      )
      .subscribe(() => void this.meStore.reload());
  }
}
