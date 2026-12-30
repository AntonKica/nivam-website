// Route guard for /admin/* pages (docs/007-user-mgmt, docs/009 (c)): resolves /api/me and
// requires the administrator role; otherwise redirects to /login with the attempted URL as
// `redirect` (honored by /login only after a FRESH login — an already-logged-in visitor is
// sent to '/', which avoids guard loops for non-admins). The server re-checks every
// /api/users* call with 403 — this guard is UX only.
import { inject } from '@angular/core';
import { CanActivateFn, Router } from '@angular/router';
import { firstValueFrom } from 'rxjs';
import { ApiService } from './api.service';
import { isAdmin } from './pure';

export const adminGuard: CanActivateFn = async (_route, state) => {
  const api = inject(ApiService);
  const router = inject(Router);
  try {
    const me = await firstValueFrom(api.me());
    if (isAdmin(me.roles)) return true;
  } catch {
    // not logged in
  }
  return router.createUrlTree(['/login'], { queryParams: { redirect: state.url } });
};
