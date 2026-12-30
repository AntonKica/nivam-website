// Documents page for a whole round — category is per file (legacy:
// documents_round.html + Alpine 'documents_round'). Route: /documents/:pos/:round.
// Submit groups staged entries by category and POSTs once per category;
// the document list is fetched per category and tagged with category_code.
import { Component, computed, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { ActivatedRoute, RouterLink } from '@angular/router';
import { Title } from '@angular/platform-browser';
import { firstValueFrom, of } from 'rxjs';
import { catchError } from 'rxjs/operators';
import { ApiService, apiErrorMessage } from '../core/api.service';
import type { CodeNameRow, DocumentRow, PosCategoryRow, PosRow } from '../core/api.models';
import {
  breadcrumb,
  buildFilenameRx,
  nameFromAttrs,
  posInfoItems,
  schoolYearLabel,
  submittedGroups,
  validateEntry,
  yyOf,
  type PosInfoItem,
  type ValidateResult,
} from '../core/pure';

import {
  entryGroups,
  stageFiles,
  toSubmitEntries,
  withoutSubmitted,
  type StagedEntry,
} from './documents-view';

/** A submitted document row tagged with its category (legacy spread {...row, category_code}). */
export type CategorizedRow = DocumentRow & { category_code: string };

@Component({
  selector: 'app-documents-round',
  imports: [FormsModule, RouterLink],
  templateUrl: './documents-round.html',
  styleUrl: './documents.css',
})
export class DocumentsRound {
  private readonly api = inject(ApiService);
  private readonly route = inject(ActivatedRoute);
  private readonly title = inject(Title);

  protected readonly pos = this.route.snapshot.paramMap.get('pos') ?? '';
  protected readonly round = this.route.snapshot.paramMap.get('round') ?? '';
  /** Breadcrumb under the h1 (docs/009 (a)); documents pages show the podklady context. */
  protected readonly crumbs = breadcrumb(this.pos, this.round, null);
  protected readonly yy = yyOf();

  protected readonly posInfo = signal<PosRow | null>(null);
  /** Pos info block under h2 (docs/009). */
  protected readonly posName = signal('');
  protected readonly posMeta = signal<PosInfoItem[]>([]);
  protected readonly partCodes = signal<CodeNameRow[]>([]);
  protected readonly typeCodes = signal<CodeNameRow[]>([]);
  protected readonly categoryDocs = signal<PosCategoryRow[]>([]);
  protected readonly submitted = signal<CategorizedRow[]>([]);
  protected readonly entries = signal<StagedEntry[]>([]);
  protected readonly message = signal('');

  private filenameRx: RegExp | null = null;
  private uidSeq = 0;

  protected readonly submittedGroups = computed(() =>
    submittedGroups(this.submitted()).map((g) => ({ ...g, rows: g.rows as CategorizedRow[] })),
  );
  protected readonly canSubmit = computed(() => {
    const es = this.entries();
    return es.length > 0 && !es.some((e) => this.validate(e).errors.length > 0);
  });

  constructor() {
    this.title.setTitle('Odovzdávanie dokumentov – kolo');
    void this.load();
  }

  private async load(): Promise<void> {
    const [poses, rounds, parts, types, allCats] = await Promise.all([
      firstValueFrom(this.api.enumPos()),
      firstValueFrom(this.api.enumRound()),
      firstValueFrom(this.api.enumDocumentParts()),
      firstValueFrom(this.api.enumDocumentTypes()),
      firstValueFrom(this.api.enumPosCategories()),
    ]);
    const posRow = poses.find((p) => p.code === this.pos);
    this.posInfo.set(posRow ?? null);
    const roundRow = rounds.find((r) => r.code === this.round);
    this.posName.set(posRow?.name ?? this.pos);
    const cats = allCats.filter((c) => c.pos_code === this.pos);
    this.posMeta.set(
      posInfoItems({
        volume: posRow?.volume ?? null,
        round: roundRow?.name ?? this.round,
        year: schoolYearLabel(this.yy),
        category: cats.length > 0 ? cats.map((c) => c.category_code).join(', ') : null,
      }),
    );
    this.partCodes.set(parts);
    this.typeCodes.set(types);
    this.categoryDocs.set(cats);
    this.filenameRx = buildFilenameRx(poses, rounds, parts, types, cats);
    await this.fetchSubmitted(cats);
  }

  /** Fetch the document list per category, tagged with category_code (404 -> []). */
  private async fetchSubmitted(cats: PosCategoryRow[]): Promise<void> {
    const lists = await Promise.all(
      cats.map((c) =>
        firstValueFrom(
          this.api
            .documentList(this.pos, this.round, c.category_code)
            .pipe(catchError(() => of([] as DocumentRow[]))),
        ).then((rows) =>
          rows.map((r): CategorizedRow => ({ ...r, category_code: c.category_code })),
        ),
      ),
    );
    this.submitted.set(lists.flat());
  }

  /* ---------- staging ---------- */

  protected addFiles(ev: Event): void {
    const input = ev.target as HTMLInputElement;
    const r = stageFiles(
      this.entries(),
      input.files ?? [],
      this.filenameRx,
      this.categoryDocs(),
      true,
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
        expectedDocCode: (attrs, parsed) => {
          const sel = this.categoryDocs().find((c) => c.category_code === attrs.category);
          return sel ? sel.category_code_document || '' : parsed.category_code_document;
        },
      },
      e,
      this.entries(),
      this.submitted(),
      true,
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
        categoryDocs: this.categoryDocs(),
      },
      e.attrs,
      true,
    );
  }

  protected docName(s: CategorizedRow): string {
    return nameFromAttrs(
      {
        posInfo: this.posInfo(),
        round: this.round,
        yy: this.yy,
        categoryDocs: this.categoryDocs(),
      },
      {
        category: s.category_code,
        part: s.document_part,
        type: s.document_type,
        is_hungarian: !!s.is_hungarian,
        ext: s.document_ext,
      },
      true,
    );
  }

  protected partName(code: string): string {
    return this.partCodes().find((p) => p.code === code)?.name ?? code;
  }

  protected typeName(code: string): string {
    return this.typeCodes().find((t) => t.code === code)?.name ?? code;
  }

  /* ---------- submit (one POST per category) / delete ---------- */

  protected async submitAll(): Promise<void> {
    for (const [cat, list] of entryGroups(this.entries())) {
      try {
        await firstValueFrom(
          this.api.documentSubmit(
            this.pos,
            this.round,
            cat ?? '',
            toSubmitEntries(list as StagedEntry[]),
          ),
        );
      } catch (e) {
        this.message.set('Chyba pri odosielaní (kategória ' + cat + '): ' + apiErrorMessage(e));
        return; // legacy stopped at the first failing category
      }
    }
    // legacy did window.location.reload(); re-fetch all category lists instead
    await this.fetchSubmitted(this.categoryDocs());
    this.entries.set([]);
    this.message.set('');
  }

  protected async deleteDoc(s: CategorizedRow): Promise<void> {
    try {
      await firstValueFrom(
        this.api.documentDelete(this.pos, this.round, s.category_code, {
          document_part: s.document_part,
          document_type: s.document_type,
          document_ext: s.document_ext,
          is_hungarian: !!s.is_hungarian,
        }),
      );
      this.submitted.set(withoutSubmitted(this.submitted(), s, true));
      this.message.set('Vymazané: ' + this.docName(s));
    } catch (e) {
      this.message.set('Chyba pri mazaní: ' + apiErrorMessage(e));
    }
  }
}
