// Documents page, fixed category (legacy: documents.html + Alpine 'documents').
// Route: /documents/:pos/:round/:category. Staging/validation delegate to
// core/pure.ts + documents-view.ts; submit/delete go through ApiService.
import { Component, computed, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { ActivatedRoute, RouterLink } from '@angular/router';
import { Title } from '@angular/platform-browser';
import { firstValueFrom, of } from 'rxjs';
import { catchError } from 'rxjs/operators';
import { ApiService, apiErrorMessage } from '../core/api.service';
import type {
  CodeNameRow,
  DocumentRow,
  PosCategoryRow,
  PosRow,
  RoundInfo,
} from '../core/api.models';
import {
  breadcrumb,
  buildFilenameRx,
  nameFromAttrs,
  posInfoItems,
  schoolYearLabel,
  toIso,
  validateEntry,
  yyOf,
  type PosInfoItem,
  type ValidateResult,
} from '../core/pure';
import { stageFiles, toSubmitEntries, withoutSubmitted, type StagedEntry } from './documents-view';

@Component({
  selector: 'app-documents',
  imports: [FormsModule, RouterLink],
  templateUrl: './documents.html',
  styleUrl: './documents.css',
})
export class Documents {
  private readonly api = inject(ApiService);
  private readonly route = inject(ActivatedRoute);
  private readonly title = inject(Title);

  protected readonly pos = this.route.snapshot.paramMap.get('pos') ?? '';
  protected readonly round = this.route.snapshot.paramMap.get('round') ?? '';
  protected readonly category = this.route.snapshot.paramMap.get('category') ?? '';
  /** Breadcrumb under the h1 (docs/009 (a)). */
  protected readonly crumbs = breadcrumb(this.pos, this.round, this.category);
  protected readonly yy = yyOf();

  protected readonly posInfo = signal<PosRow | null>(null);
  /** Pos info block under h2 (docs/009). */
  protected readonly posName = signal('');
  protected readonly posMeta = signal<PosInfoItem[]>([]);
  protected readonly partCodes = signal<CodeNameRow[]>([]);
  protected readonly typeCodes = signal<CodeNameRow[]>([]);
  protected readonly categoryDocs = signal<PosCategoryRow[]>([]);
  protected readonly categoryDocCode = signal('');
  protected readonly submitted = signal<DocumentRow[]>([]);
  protected readonly entries = signal<StagedEntry[]>([]);
  protected readonly message = signal('');
  protected readonly roundInfo = signal<RoundInfo | null>(null);
  protected readonly riMessage = signal('');
  protected riEdit = { received_on: '', distributed_on: '' };

  private filenameRx: RegExp | null = null;
  private uidSeq = 0;

  protected readonly canSubmit = computed(() => {
    const es = this.entries();
    return es.length > 0 && !es.some((e) => this.validate(e).errors.length > 0);
  });

  constructor() {
    this.title.setTitle('Odovzdávanie dokumentov');
    void this.load();
  }

  private async load(): Promise<void> {
    const [poses, rounds, parts, types, allCats, docs, info] = await Promise.all([
      firstValueFrom(this.api.enumPos()),
      firstValueFrom(this.api.enumRound()),
      firstValueFrom(this.api.enumDocumentParts()),
      firstValueFrom(this.api.enumDocumentTypes()),
      firstValueFrom(this.api.enumPosCategories()),
      // 404 (no pos_round_category entry) -> empty list, like the legacy client
      firstValueFrom(
        this.api
          .documentList(this.pos, this.round, this.category)
          .pipe(catchError(() => of([] as DocumentRow[]))),
      ),
      firstValueFrom(
        this.api.roundInfoGet(this.pos, this.round, this.category).pipe(catchError(() => of(null))),
      ),
    ]);
    const posRow = poses.find((p) => p.code === this.pos);
    this.posInfo.set(posRow ?? null);
    const roundRow = rounds.find((r) => r.code === this.round);
    this.posName.set(posRow?.name ?? this.pos);
    this.posMeta.set(
      posInfoItems({
        volume: posRow?.volume ?? null,
        round: roundRow?.name ?? this.round,
        year: schoolYearLabel(this.yy),
        category: this.category,
      }),
    );
    this.partCodes.set(parts);
    this.typeCodes.set(types);
    const cats = allCats.filter((c) => c.pos_code === this.pos);
    this.categoryDocs.set(cats);
    const cur = cats.find((c) => c.category_code === this.category);
    this.categoryDocCode.set(cur ? cur.category_code_document : this.category);
    this.submitted.set(docs);
    if (info) {
      this.roundInfo.set(info);
      this.riEdit.received_on = toIso(info.received_on);
      this.riEdit.distributed_on = toIso(info.distributed_on || '');
    }
    this.filenameRx = buildFilenameRx(poses, rounds, parts, types, cats);
  }

  /* ---------- staging ---------- */

  protected addFiles(ev: Event): void {
    const input = ev.target as HTMLInputElement;
    const r = stageFiles(
      this.entries(),
      input.files ?? [],
      this.filenameRx,
      this.categoryDocs(),
      false,
      this.uidSeq,
    );
    this.entries.set(r.entries);
    this.uidSeq = r.uidSeq;
    this.message.set(r.skipped.length ? 'Preskočené (už pridané): ' + r.skipped.join(', ') : '');
    input.value = '';
  }

  protected remove(uid: number): void {
    this.entries.update((l) => l.filter((e) => e.uid !== uid));
  }

  protected clearAll(): void {
    this.entries.set([]);
    this.message.set('');
  }

  /** ngModel mutates entry attrs in place; bump the signal so computed/template refresh. */
  protected touch(): void {
    this.entries.update((l) => [...l]);
  }

  /* ---------- validation / names ---------- */

  protected validate(e: StagedEntry): ValidateResult {
    return validateEntry(
      {
        posInfo: this.posInfo(),
        round: this.round,
        yy: this.yy,
        expectedDocCode: () => this.categoryDocCode(),
      },
      e,
      this.entries(),
      this.submitted(),
      false,
    );
  }

  protected statusOf(e: StagedEntry): string[] {
    const v = this.validate(e);
    return v.errors.concat(v.warnings);
  }

  protected generatedName(e: StagedEntry): string {
    return nameFromAttrs(
      {
        posInfo: this.posInfo(),
        round: this.round,
        yy: this.yy,
        categoryDocCode: this.categoryDocCode(),
      },
      e.attrs,
      false,
    );
  }

  protected docName(s: DocumentRow): string {
    return nameFromAttrs(
      {
        posInfo: this.posInfo(),
        round: this.round,
        yy: this.yy,
        categoryDocCode: this.categoryDocCode(),
      },
      {
        part: s.document_part,
        type: s.document_type,
        is_hungarian: !!s.is_hungarian,
        ext: s.document_ext,
      },
      false,
    );
  }

  protected partName(code: string): string {
    return this.partCodes().find((p) => p.code === code)?.name ?? code;
  }

  protected typeName(code: string): string {
    return this.typeCodes().find((t) => t.code === code)?.name ?? code;
  }

  /* ---------- round-info ---------- */

  protected async saveRoundInfo(): Promise<void> {
    if (!this.riEdit.received_on) {
      this.riMessage.set('Dátum odovzdania je povinný.');
      return;
    }
    try {
      const info = await firstValueFrom(
        this.api.roundInfoUpdate(this.pos, this.round, this.category, {
          received_on: this.riEdit.received_on,
          distributed_on: this.riEdit.distributed_on || null,
        }),
      );
      this.roundInfo.set(info);
      this.riEdit.received_on = toIso(info.received_on);
      this.riEdit.distributed_on = toIso(info.distributed_on || '');
      this.riMessage.set('Uložené.');
    } catch (e) {
      this.riMessage.set('Chyba pri ukladaní: ' + apiErrorMessage(e));
    }
  }

  /* ---------- submit / delete ---------- */

  protected async submitAll(): Promise<void> {
    try {
      await firstValueFrom(
        this.api.documentSubmit(
          this.pos,
          this.round,
          this.category,
          toSubmitEntries(this.entries()),
        ),
      );
      // legacy did window.location.reload(); re-fetch the list instead
      this.submitted.set(
        await firstValueFrom(this.api.documentList(this.pos, this.round, this.category)),
      );
      this.entries.set([]);
      this.message.set('');
    } catch (e) {
      this.message.set('Chyba pri odosielaní: ' + apiErrorMessage(e));
    }
  }

  protected async deleteDoc(s: DocumentRow): Promise<void> {
    try {
      await firstValueFrom(
        this.api.documentDelete(this.pos, this.round, this.category, {
          document_part: s.document_part,
          document_type: s.document_type,
          document_ext: s.document_ext,
          is_hungarian: !!s.is_hungarian,
        }),
      );
      this.submitted.set(withoutSubmitted(this.submitted(), s, false));
      this.message.set('Vymazané: ' + this.docName(s));
    } catch (e) {
      this.message.set('Chyba pri mazaní: ' + apiErrorMessage(e));
    }
  }
}
