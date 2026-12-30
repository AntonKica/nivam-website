// Termínovník page (legacy: terminovnik.html + Alpine 'terminovnik').
// Route: 'terminovnik' (the '' route is the home page, docs/009).
// View-model logic lives in terminovnik-view.ts.
import { Component, inject, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { Title } from '@angular/platform-browser';
import { firstValueFrom } from 'rxjs';
import { ApiService, apiErrorMessage } from '../core/api.service';
import { schoolYearLabel, yyOf } from '../core/pure';
import {
  cellLabel,
  cellTitle,
  flattenTerminovnik,
  sortRounds,
  type RoundHead,
  type TermRow,
} from './terminovnik-view';

@Component({
  selector: 'app-terminovnik',
  imports: [RouterLink],
  templateUrl: './terminovnik.html',
})
export class Terminovnik {
  private readonly api = inject(ApiService);
  private readonly title = inject(Title);

  protected readonly loading = signal(true);
  protected readonly error = signal('');
  protected readonly rounds = signal<RoundHead[]>([]);
  protected readonly rows = signal<TermRow[]>([]);
  protected readonly schoolYear = schoolYearLabel(yyOf());
  protected readonly cellLabel = cellLabel;
  protected readonly cellTitle = cellTitle;

  constructor() {
    this.title.setTitle('Termínovník');
    void this.load();
  }

  private async load(): Promise<void> {
    try {
      const [data, poses, roundsAll] = await Promise.all([
        firstValueFrom(this.api.terminovnik()),
        firstValueFrom(this.api.enumPos()),
        firstValueFrom(this.api.enumRound()),
      ]);
      const heads = sortRounds(roundsAll);
      this.rounds.set(heads);
      this.rows.set(flattenTerminovnik(data, poses, heads));
    } catch (e) {
      this.error.set(apiErrorMessage(e));
    } finally {
      this.loading.set(false);
    }
  }
}
