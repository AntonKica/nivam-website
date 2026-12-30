// Admin role-mapping page (docs/007-user-mgmt, docs/008-csv-import). Shows ALL poses, each with
// a chairman select and a table of author_leader rows (view mode shows only users with an
// author_leader row at that pos). "Upraviť" starts edit mode for ALL poses at once: the whole
// mapping stages locally in a draft (RoleMappingRequest); "Zrušiť" discards it (no request),
// "Uložiť zmeny" sends ONE bulk PUT /api/role-mapping (replace semantics on the collection,
// single tx server-side; poses absent from the body are emptied) and reloads. On error the
// draft is KEPT and the page stays in edit mode — the failed PUT was validated before any write,
// so the server state is unchanged and the user can fix the draft and submit again.
// "Importovať CSV" parses a role-mapping csv (parseRoleMappingCsv): per-row errors reject the
// whole file and leave the draft untouched; on success the parsed mapping becomes the draft
// (edit mode on, not yet submitted — the admin can still adjust before "Uložiť zmeny").
// Route: /admin/user-management/role-mapping.
import { Component, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { RouterLink } from '@angular/router';
import { Title } from '@angular/platform-browser';
import { firstValueFrom } from 'rxjs';
import { ApiService, apiErrorMessage, apiRowErrors } from '../../core/api.service';
import type {
  LeaderEntryRequest,
  PosCategoryRow,
  PosRow,
  RoleMappingRequest,
  RowError,
  UserRow,
} from '../../core/api.models';
import { downloadTextFile } from '../../core/download';
import type { CsvRowError } from '../../core/pure';
import {
  ROLE_MAPPING_CSV_TEMPLATE,
  appendLeader,
  assignableUsers,
  categoriesOfPos,
  chairmanIdOf,
  draftLeads,
  entryFromUsers,
  entryOf,
  leadsCategory,
  nextAppendableUser,
  parseRoleMappingCsv,
  removeLeaderAt,
  roleMappingFromUsers,
  usernameOf,
  withChairman,
  withLeaderCategory,
  withLeaderUser,
  withoutLeaderCategory,
} from '../user-management/user-management-view';

@Component({
  selector: 'app-role-mapping',
  imports: [FormsModule, RouterLink],
  templateUrl: './role-mapping.html',
})
export class RoleMapping {
  private readonly api = inject(ApiService);
  private readonly title = inject(Title);

  protected readonly loading = signal(true);
  protected readonly error = signal('');
  protected readonly users = signal<UserRow[]>([]);
  protected readonly poses = signal<PosRow[]>([]);
  protected readonly posCats = signal<PosCategoryRow[]>([]);
  protected readonly busy = signal(false);

  /** Whole-mapping edit mode (all poses at once), and its staged draft. */
  protected readonly editing = signal(false);
  protected readonly draft = signal<RoleMappingRequest | null>(null);

  // role-mapping csv import state (docs/008)
  protected readonly mappingCsvName = signal('');
  protected readonly mappingCsvFileError = signal('');
  protected readonly mappingCsvErrors = signal<CsvRowError[]>([]);
  /** Per-row errors of a failed PUT (422 validation_failed) — shown next to the kept draft. */
  protected readonly mappingServerErrors = signal<RowError[]>([]);

  constructor() {
    this.title.setTitle('Role podľa súťaží');
    void this.load();
  }

  private async load(): Promise<void> {
    try {
      const [users, poses, posCats] = await Promise.all([
        firstValueFrom(this.api.listUsers()),
        firstValueFrom(this.api.enumPos()),
        firstValueFrom(this.api.enumPosCategories()),
      ]);
      this.users.set(users);
      this.poses.set(poses);
      this.posCats.set(posCats);
    } catch (e) {
      this.error.set(apiErrorMessage(e));
    } finally {
      this.loading.set(false);
    }
  }

  protected categoriesOfPos(pos: string): string[] {
    return categoriesOfPos(this.posCats(), pos);
  }

  /** Users eligible for pos roles (type == competition_official; admins get 403). */
  protected assignable(): UserRow[] {
    return assignableUsers(this.users());
  }

  protected usernameOf(userId: number): string {
    return usernameOf(this.users(), userId);
  }

  private draftEntry(pos: string): RoleMappingRequest['poses'][number] {
    return entryOf(this.draft() ?? { poses: [] }, pos);
  }

  /** Leader rows of the pos: draft rows while editing, server state otherwise. */
  protected leaderRows(pos: string): LeaderEntryRequest[] {
    if (this.editing()) return this.draftEntry(pos).leaders;
    return entryFromUsers(this.users(), pos).leaders;
  }

  /** Displayed chairman id: draft while editing, server state otherwise. */
  protected chairmanShown(pos: string): number | null {
    if (this.editing()) return this.draftEntry(pos).chairman;
    return chairmanIdOf(this.users(), pos);
  }

  /** Displayed checkbox state: draft while editing, server state otherwise. */
  protected leadsShown(pos: string, userId: number, category: string): boolean {
    if (this.editing()) {
      const d = this.draft();
      return d ? draftLeads(d, pos, userId, category) : false;
    }
    return leadsCategory(this.users(), pos, userId, category);
  }

  protected startEdit(): void {
    this.error.set('');
    this.mappingServerErrors.set([]);
    this.draft.set(roleMappingFromUsers(this.users(), this.poses()));
    this.editing.set(true);
  }

  protected cancelEdit(): void {
    this.editing.set(false);
    this.draft.set(null);
    this.mappingServerErrors.set([]);
    this.mappingCsvName.set('');
    this.mappingCsvFileError.set('');
    this.mappingCsvErrors.set([]);
  }

  protected setDraftChairman(pos: string, userId: number | null): void {
    this.draft.update((d) => (d ? withChairman(d, pos, userId) : d));
  }

  protected setLeaderUser(pos: string, index: number, userId: number): void {
    this.draft.update((d) => (d ? withLeaderUser(d, pos, index, userId) : d));
  }

  protected toggleDraftLeader(pos: string, userId: number, category: string): void {
    this.draft.update((d) => {
      if (!d) return d;
      return draftLeads(d, pos, userId, category)
        ? withoutLeaderCategory(d, pos, userId, category)
        : withLeaderCategory(d, pos, userId, category);
    });
  }

  protected removeLeaderRow(pos: string, index: number): void {
    this.draft.update((d) => (d ? removeLeaderAt(d, pos, index) : d));
  }

  protected canAppendRow(): boolean {
    const d = this.draft();
    return this.editing() && d !== null && nextAppendableUser(d, this.users()) !== null;
  }

  protected appendLeaderRow(pos: string): void {
    this.draft.update((d) => {
      const next = d ? nextAppendableUser(d, this.users()) : null;
      return d && next ? appendLeader(d, pos, next.id) : d;
    });
  }

  protected async submitEdit(): Promise<void> {
    const req = this.draft();
    if (!req) return;
    if (await this.save(req)) this.cancelEdit();
  }

  /**
   * The single bulk PUT /api/role-mapping. Returns true on success (data reloaded); on error
   * shows the server message (+ per-row errors) and returns false WITHOUT reloading — the draft
   * stays, edit mode stays, so the user can edit once more and resubmit (the failed PUT wrote
   * nothing: validation happens before any write).
   */
  private async save(req: RoleMappingRequest): Promise<boolean> {
    this.error.set('');
    this.mappingServerErrors.set([]);
    this.busy.set(true);
    try {
      await firstValueFrom(this.api.updateRoleMapping(req));
      await this.load();
      return true;
    } catch (e) {
      this.error.set(apiErrorMessage(e));
      this.mappingServerErrors.set(apiRowErrors(e));
      return false;
    } finally {
      this.busy.set(false);
    }
  }

  // --- csv import (docs/008): whole-file rejection on any per-row error ---

  protected async onMappingCsvFile(event: Event): Promise<void> {
    const input = event.target as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    const text = await file.text();
    input.value = ''; // allow re-picking the same file
    const res = parseRoleMappingCsv(text, {
      users: this.assignable(),
      posCodes: this.poses().map((p) => p.code),
      categoriesOfPos: (pos) => this.categoriesOfPos(pos),
    });
    if (res.fileError) {
      this.mappingCsvName.set(file.name);
      this.mappingCsvFileError.set(`${file.name}: ${res.fileError}`);
      this.mappingCsvErrors.set(res.errors);
      return;
    }
    if (res.errors.length > 0) {
      this.mappingCsvName.set(file.name);
      this.mappingCsvFileError.set('');
      this.mappingCsvErrors.set(res.errors);
      return; // whole file rejected; the current draft (if any) stays untouched
    }
    if (res.mapping) {
      this.error.set('');
      this.mappingServerErrors.set([]);
      this.mappingCsvName.set(file.name);
      this.mappingCsvFileError.set('');
      this.mappingCsvErrors.set([]);
      this.draft.set(res.mapping);
      this.editing.set(true); // staged, NOT submitted — admin can adjust, then "Uložiť zmeny"
    }
  }

  protected downloadMappingTemplate(): void {
    downloadTextFile('role-mapping-template.csv', ROLE_MAPPING_CSV_TEMPLATE, 'text/csv');
  }
}
