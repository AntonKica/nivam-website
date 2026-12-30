// Podklady detail (legacy: podklady.html + Alpine 'podklady').
// Route: /podklady/:pos/:round/:category. View helpers in podklady-view.ts.
import { HttpErrorResponse } from '@angular/common/http';
import { Component, inject, signal } from '@angular/core';
import { ActivatedRoute, RouterLink } from '@angular/router';
import { Title } from '@angular/platform-browser';
import { firstValueFrom, of } from 'rxjs';
import { catchError } from 'rxjs/operators';
import { ApiService, apiErrorMessage } from '../core/api.service';
import type { PodkladyResponse, PosRow, RoundInfo } from '../core/api.models';
import { breadcrumb, schoolYearLabel, yyOf } from '../core/pure';
import { orDash, posInfoItems, type PosInfoItem } from './podklady-view';

@Component({
  selector: 'app-podklady',
  imports: [RouterLink],
  templateUrl: './podklady.html',
  styleUrl: './podklady.css',
})
export class Podklady {
  private readonly api = inject(ApiService);
  private readonly route = inject(ActivatedRoute);
  private readonly title = inject(Title);

  protected readonly pos = this.route.snapshot.paramMap.get('pos') ?? '';
  protected readonly round = this.route.snapshot.paramMap.get('round') ?? '';
  protected readonly category = this.route.snapshot.paramMap.get('category') ?? '';
  /** Breadcrumb under the h1 (docs/009 (a)). */
  protected readonly crumbs = breadcrumb(this.pos, this.round, this.category);

  protected readonly loading = signal(true);
  protected readonly error = signal('');
  protected readonly data = signal<PodkladyResponse | null>(null);
  protected readonly info = signal<RoundInfo | null>(null);
  protected readonly orDash = orDash;
  /** Pos info block under h2 (docs/009). */
  protected readonly posName = signal('');
  protected readonly posInfo = signal<PosInfoItem[]>([]);

  constructor() {
    this.title.setTitle('Podklady');
    void this.load();
  }

  private async load(): Promise<void> {
    try {
      const [data, info, poses] = await Promise.all([
        firstValueFrom(this.api.podklady(this.pos, this.round, this.category)),
        // a missing round-info row (404) just means "no data yet"
        firstValueFrom(
          this.api
            .roundInfoGet(this.pos, this.round, this.category)
            .pipe(catchError(() => of(null))),
        ),
        firstValueFrom(this.api.enumPos()),
      ]);
      this.data.set(data);
      this.info.set(info);
      const posRow: PosRow | undefined = poses.find((p) => p.code === this.pos);
      this.posName.set(posRow?.name ?? this.pos);
      this.posInfo.set(
        posInfoItems({
          volume: posRow?.volume ?? null,
          round: data.round_label,
          year: schoolYearLabel(yyOf()),
          category: data.category_code,
          termin: data.termin || null,
        }),
      );
    } catch (e) {
      this.error.set(
        e instanceof HttpErrorResponse && e.status === 404 ? 'Neexistuje' : apiErrorMessage(e),
      );
    } finally {
      this.loading.set(false);
    }
  }
}
