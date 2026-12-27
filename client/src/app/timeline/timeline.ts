// Timeline page (legacy: timeline.html + Alpine 'timeline').
// Route: /timeline. Bucketing/formatting logic is pure.ts (bucketView, dateText,
// statusText) — already covered by pure.spec.ts, so this component is a thin
// fetch + render.
import { Component, inject, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { Title } from '@angular/platform-browser';
import { firstValueFrom } from 'rxjs';
import { ApiService, apiErrorMessage } from '../core/api.service';
import type { TimelineEntry } from '../core/api.models';
import { bucketView, dateText, statusText, type ViewItem } from '../core/pure';

@Component({
  selector: 'app-timeline',
  imports: [RouterLink],
  templateUrl: './timeline.html',
  styleUrl: './timeline.css',
})
export class Timeline {
  private readonly api = inject(ApiService);
  private readonly title = inject(Title);

  protected readonly loading = signal(true);
  protected readonly error = signal('');
  protected readonly view = signal<ViewItem<TimelineEntry>[]>([]);
  protected readonly dateText = dateText;
  protected readonly statusText = statusText;

  constructor() {
    this.title.setTitle('Prehľad kôl');
    void this.load();
  }

  private async load(): Promise<void> {
    try {
      const entries = await firstValueFrom(this.api.timeline());
      this.view.set(bucketView(entries));
    } catch (e) {
      this.error.set(apiErrorMessage(e));
    } finally {
      this.loading.set(false);
    }
  }
}
