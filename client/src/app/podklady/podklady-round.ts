// Podklady round overview (legacy: podklady_round.html + Alpine 'podklady_round').
// Route: /podklady/:pos/:round. View helpers in podklady-view.ts.
import { Component, inject, signal } from '@angular/core';
import { ActivatedRoute, RouterLink } from '@angular/router';
import { Title } from '@angular/platform-browser';
import { firstValueFrom } from 'rxjs';
import { ApiService, apiErrorMessage } from '../core/api.service';
import type { RoundInfoListRow } from '../core/api.models';
import { breadcrumb, schoolYearLabel, yyOf } from '../core/pure';
import {
  orDash,
  podkladyHeading,
  posInfoItems,
  rowsForRound,
  termText,
  type PosInfoItem,
} from './podklady-view';

@Component({
  selector: 'app-podklady-round',
  imports: [RouterLink],
  templateUrl: './podklady-round.html',
  styleUrl: './podklady.css',
})
export class PodkladyRound {
  private readonly api = inject(ApiService);
  private readonly route = inject(ActivatedRoute);
  private readonly title = inject(Title);

  protected readonly pos = this.route.snapshot.paramMap.get('pos') ?? '';
  protected readonly round = this.route.snapshot.paramMap.get('round') ?? '';
  /** Breadcrumb under the h1 (docs/009 (a)). */
  protected readonly crumbs = breadcrumb(this.pos, this.round, null);

  protected readonly loading = signal(true);
  protected readonly error = signal('');
  protected readonly heading = signal('');
  protected readonly rows = signal<RoundInfoListRow[]>([]);
  protected readonly termText = termText;
  protected readonly orDash = orDash;
  /** Pos info block under h2 (docs/009). */
  protected readonly posName = signal('');
  protected readonly posInfo = signal<PosInfoItem[]>([]);

  constructor() {
    this.title.setTitle('Podklady – kolo');
    void this.load();
  }

  private async load(): Promise<void> {
    try {
      const [poses, rounds, all] = await Promise.all([
        firstValueFrom(this.api.enumPos()),
        firstValueFrom(this.api.enumRound()),
        firstValueFrom(this.api.roundInfoList(this.pos)),
      ]);
      const pos = poses.find((p) => p.code === this.pos);
      const round = rounds.find((r) => r.code === this.round);
      this.heading.set(podkladyHeading(pos, round, this.pos, this.round));
      const rows = rowsForRound(all, this.round);
      this.rows.set(rows);
      // pos info block (docs/009): category = all categories of this round
      this.posName.set(pos?.name ?? this.pos);
      this.posInfo.set(
        posInfoItems({
          volume: pos?.volume ?? null,
          round: round?.name ?? this.round,
          year: schoolYearLabel(yyOf()),
          category: rows.length > 0 ? rows.map((r) => r.category_code).join(', ') : null,
        }),
      );
    } catch (e) {
      this.error.set(apiErrorMessage(e));
    } finally {
      this.loading.set(false);
    }
  }
}
