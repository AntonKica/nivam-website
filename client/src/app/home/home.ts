// Home page (docs/009): route '' — top page with the app title and the list of main pages.
// The admin link (Správa používateľov) lives HERE, not in the global auth bar.
import { Component, inject, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { Title } from '@angular/platform-browser';
import { firstValueFrom } from 'rxjs';
import { ApiService } from '../core/api.service';
import { isAdmin, schoolYearLabel, yyOf } from '../core/pure';

@Component({
  selector: 'app-home',
  imports: [RouterLink],
  templateUrl: './home.html',
})
export class Home {
  private readonly title = inject(Title);
  private readonly api = inject(ApiService);

  /** Current school year, e.g. "2026/2027" (same derivation as the terminovník page). */
  protected readonly schoolYear = schoolYearLabel(yyOf());
  protected readonly admin = signal(false);

  constructor() {
    this.title.setTitle('NIVaM');
    void this.load();
  }

  private async load(): Promise<void> {
    try {
      const me = await firstValueFrom(this.api.me());
      this.admin.set(isAdmin(me.roles));
    } catch {
      this.admin.set(false); // not logged in — no admin link
    }
  }
}
