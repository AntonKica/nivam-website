// Route guard for pages that need ANY logged-in user (docs/009: /account). Redirects to
// /login with the attempted URL as `redirect` when not logged in. The server re-checks
// auth on the API calls themselves (401) — this guard is UX only.
import { inject } from '@angular/core';
import { CanActivateFn, Router } from '@angular/router';
import { firstValueFrom } from 'rxjs';
import { ApiService } from './api.service';

export const authGuard: CanActivateFn = async (_route, state) => {
  const api = inject(ApiService);
  const router = inject(Router);
  try {
    await firstValueFrom(api.me());
    return true;
  } catch {
    return router.createUrlTree(['/login'], { queryParams: { redirect: state.url } });
  }
};
