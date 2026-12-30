import { Routes } from '@angular/router';
import { Activate } from './activate/activate';
import { RoleMapping } from './admin/role-mapping/role-mapping';
import { UserManagement } from './admin/user-management/user-management';
import { adminGuard } from './core/admin.guard';
import { DocumentsRound } from './documents/documents-round';
import { Documents } from './documents/documents';
import { PodkladyRound } from './podklady/podklady-round';
import { Podklady } from './podklady/podklady';
import { Terminovnik } from './terminovnik/terminovnik';
import { Timeline } from './timeline/timeline';

export const routes: Routes = [
  { path: '', component: Terminovnik },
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
];
