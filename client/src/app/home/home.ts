// Home page (docs/009): route '' — top page with the app title and the list of main pages.
import { Component, inject } from '@angular/core';
import { RouterLink } from '@angular/router';
import { Title } from '@angular/platform-browser';
import { schoolYearLabel, yyOf } from '../core/pure';

@Component({
  selector: 'app-home',
  imports: [RouterLink],
  templateUrl: './home.html',
})
export class Home {
  private readonly title = inject(Title);

  /** Current school year, e.g. "2026/2027" (same derivation as the terminovník page). */
  protected readonly schoolYear = schoolYearLabel(yyOf());

  constructor() {
    this.title.setTitle('Nivam');
  }
}
