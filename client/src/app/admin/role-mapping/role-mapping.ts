// Admin role-mapping page (docs/007-user-mgmt). Per pos: a chairman select and a table of
// the pos's author_leader rows (view mode shows only users with an author_leader row at
// this pos). "Upraviť" starts edit mode for that pos: the row's first column becomes a user
// select (competition_official users only), rows can be removed/appended, categories are
// checkboxes. All changes stage locally in a draft (PosRoleMappingRequest); "Zrušiť"
// discards it (no request), "Uložiť zmeny" sends ONE bulk PUT /api/pos/{pos}/role-mapping
// (replace semantics, single tx server-side) and reloads. On error the draft is KEPT and the
// page stays in edit mode — the failed PUT was validated before any write, so the server
// state is unchanged and the user can fix the draft and submit again.
// Route: /admin/user-management/role-mapping.
import { Component, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { RouterLink } from '@angular/router';
import { Title } from '@angular/platform-browser';
import { firstValueFrom } from 'rxjs';
import { ApiService, apiErrorMessage } from '../../core/api.service';
import type {
  LeaderEntryRequest,
  PosCategoryRow,
  PosRoleMappingRequest,
  PosRow,
  UserRow,
} from '../../core/api.models';
import {
  appendLeader,
  assignableUsers,
  categoriesOfPos,
  chairmanIdOf,
  draftLeads,
  leadsCategory,
  nextAppendableUser,
  posMappingFromUsers,
  removeLeaderAt,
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

  /** Pos currently in edit mode (only one at a time), and its staged draft. */
  protected readonly editingPos = signal<string | null>(null);
  protected readonly draft = signal<PosRoleMappingRequest | null>(null);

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

  protected isEditing(pos: string): boolean {
    return this.editingPos() === pos;
  }

  /** Leader rows of the pos: draft rows while editing, server state otherwise. */
  protected leaderRows(pos: string): LeaderEntryRequest[] {
    if (this.isEditing(pos)) return this.draft()?.leaders ?? [];
    return posMappingFromUsers(this.users(), pos).leaders;
  }

  /** Displayed chairman id: draft while editing that pos, server state otherwise. */
  protected chairmanShown(pos: string): number | null {
    if (this.isEditing(pos)) return this.draft()?.chairman ?? null;
    return chairmanIdOf(this.users(), pos);
  }

  /** Displayed checkbox state: draft while editing that pos, server state otherwise. */
  protected leadsShown(pos: string, userId: number, category: string): boolean {
    if (this.isEditing(pos)) {
      return this.draft() ? draftLeads(this.draft()!, userId, category) : false;
    }
    return leadsCategory(this.users(), pos, userId, category);
  }

  protected startEdit(pos: string): void {
    this.error.set('');
    this.draft.set(posMappingFromUsers(this.users(), pos));
    this.editingPos.set(pos);
  }

  protected cancelEdit(): void {
    this.editingPos.set(null);
    this.draft.set(null);
  }

  protected setDraftChairman(userId: number | null): void {
    this.draft.update((d) => (d ? withChairman(d, userId) : d));
  }

  protected setLeaderUser(index: number, userId: number): void {
    this.draft.update((d) => (d ? withLeaderUser(d, index, userId) : d));
  }

  protected toggleDraftLeader(userId: number, category: string): void {
    this.draft.update((d) => {
      if (!d) return d;
      return draftLeads(d, userId, category)
        ? withoutLeaderCategory(d, userId, category)
        : withLeaderCategory(d, userId, category);
    });
  }

  protected removeLeaderRow(index: number): void {
    this.draft.update((d) => (d ? removeLeaderAt(d, index) : d));
  }

  protected canAppendRow(): boolean {
    const d = this.draft();
    return d !== null && nextAppendableUser(d, this.users()) !== null;
  }

  protected appendLeaderRow(): void {
    this.draft.update((d) => {
      const next = d ? nextAppendableUser(d, this.users()) : null;
      return d && next ? appendLeader(d, next.id) : d;
    });
  }

  protected async submitEdit(pos: string): Promise<void> {
    const req = this.draft();
    if (!req) return;
    if (await this.save(pos, req)) this.cancelEdit();
  }

  /**
   * The single bulk PUT. Returns true on success (data reloaded); on error shows the server
   * message and returns false WITHOUT reloading — the draft stays, edit mode stays, so the
   * user can edit once more and resubmit (the failed PUT wrote nothing: validation first).
   */
  private async save(pos: string, req: PosRoleMappingRequest): Promise<boolean> {
    this.error.set('');
    this.busy.set(true);
    try {
      await firstValueFrom(this.api.updatePosRoleMapping(pos, req));
      await this.load();
      return true;
    } catch (e) {
      this.error.set(apiErrorMessage(e));
      return false;
    } finally {
      this.busy.set(false);
    }
  }
}
