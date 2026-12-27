import { Routes } from '@angular/router';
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
];
