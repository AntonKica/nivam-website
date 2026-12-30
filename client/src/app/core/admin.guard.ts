// Route guard for /admin/* pages (docs/007-user-mgmt): resolves /api/me and requires
// the administrator role; otherwise redirects to '/'. The server re-checks every
// /api/users* call with 403 — this guard is UX only.
import { inject } from '@angular/core';
import { CanActivateFn, Router } from '@angular/router';
import { firstValueFrom } from 'rxjs';
import { ApiService } from './api.service';
import { isAdmin } from './pure';

export const adminGuard: CanActivateFn = async () => {
  const api = inject(ApiService);
  const router = inject(Router);
  try {
    const me = await firstValueFrom(api.me());
    return isAdmin(me.roles) ? true : router.createUrlTree(['/']);
  } catch {
    return router.createUrlTree(['/']);
  }
};
