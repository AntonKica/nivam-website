import { Routes } from '@angular/router';
import { Terminovnik } from './terminovnik/terminovnik';

export const routes: Routes = [
  { path: '', component: Terminovnik },
  { path: 'terminovnik', component: Terminovnik },
];
