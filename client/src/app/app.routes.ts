import { Routes } from '@angular/router';
import { PodkladyRound } from './podklady/podklady-round';
import { Podklady } from './podklady/podklady';
import { Terminovnik } from './terminovnik/terminovnik';

export const routes: Routes = [
  { path: '', component: Terminovnik },
  { path: 'terminovnik', component: Terminovnik },
  { path: 'podklady/:pos/:round', component: PodkladyRound },
  { path: 'podklady/:pos/:round/:category', component: Podklady },
];
