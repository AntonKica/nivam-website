import { Routes } from '@angular/router';
import { Account } from './account/account';
import { AccountUser } from './account-user/account-user';
import { Activate } from './activate/activate';
import { Home } from './home/home';
import { RoleMapping } from './admin/role-mapping/role-mapping';
import { UserManagement } from './admin/user-management/user-management';
import { Login } from './login/login';
import { Logout } from './logout/logout';
import { adminGuard } from './core/admin.guard';
import { authGuard } from './core/auth.guard';
import { DocumentsRound } from './documents/documents-round';
import { Documents } from './documents/documents';
import { PodkladyRound } from './podklady/podklady-round';
import { Podklady } from './podklady/podklady';
import { Terminovnik } from './terminovnik/terminovnik';
import { Timeline } from './timeline/timeline';

export const routes: Routes = [
  { path: '', component: Home }, // docs/009: top page; terminovnik lives at /terminovnik
  { path: 'terminovnik', component: Terminovnik },
  { path: 'podklady/:pos/:round', component: PodkladyRound },
  { path: 'podklady/:pos/:round/:category', component: Podklady },
  { path: 'documents/:pos/:round', component: DocumentsRound },
  { path: 'documents/:pos/:round/:category', component: Documents },
  { path: 'timeline', component: Timeline },
  // docs/007-user-mgmt: admin pages guarded client-side (server re-checks with 403)
  { path: 'admin/user-management', component: UserManagement, canActivate: [adminGuard] },
  {
    path: 'admin/user-management/role-mapping',
    component: RoleMapping,
    canActivate: [adminGuard],
  },
  { path: 'activate/:token', component: Activate },
  // docs/009: dedicated login/logout/account pages; auth bar is global (app.html)
  { path: 'login', component: Login },
  { path: 'logout', component: Logout },
  { path: 'account', component: Account, canActivate: [authGuard] },
  // docs/010: read-only profile; server allows admin or the owner (GET /api/users/{id})
  { path: 'account/:id', component: AccountUser, canActivate: [authGuard] },
];
