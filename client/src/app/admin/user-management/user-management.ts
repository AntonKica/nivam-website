// Admin user-management page (docs/007-user-mgmt, docs/008-csv-import): user table with
// per-state actions; create-user form ({username} only — type is always competition_official,
// roles are assigned on the role-mapping page via PUT /api/role-mapping); bulk CSV import of
// users (POST /api/users with a list — 201 returns each created user with its activation
// token); issued activation tokens shown to the admin (handed over out-of-band — no email yet).
// Route: /admin/user-management (adminGuard). View-model logic in user-management-view.ts.
import { Component, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { RouterLink } from '@angular/router';
import { Title } from '@angular/platform-browser';
import { firstValueFrom } from 'rxjs';
import { ApiService, apiErrorMessage, apiRowErrors } from '../../core/api.service';
import type { CreateUserRequest, UserAction, UserRow } from '../../core/api.models';
import { downloadTextFile } from '../../core/download';
import { validateUsername, type CsvRowError } from '../../core/pure';
import {
  USER_CSV_TEMPLATE,
  actionLabel,
  parseUserCsv,
  roleSummary,
  stateLabel,
  typeLabel,
  userActions,
} from './user-management-view';

@Component({
  selector: 'app-user-management',
  imports: [FormsModule, RouterLink],
  templateUrl: './user-management.html',
})
export class UserManagement {
  private readonly api = inject(ApiService);
  private readonly title = inject(Title);

  protected readonly loading = signal(true);
  protected readonly error = signal('');
  protected readonly users = signal<UserRow[]>([]);
  /** Freshly issued activation tokens (shown so the admin can hand them to the users). */
  protected readonly tokens = signal<{ username: string; token: string }[]>([]);
  protected readonly busy = signal(false);

  // create form: {username} only — type is always competition_official (docs/008)
  protected username = '';
  protected readonly formError = signal('');

  // user csv import (docs/008): validated preview + per-row errors, one bulk POST on confirm
  protected readonly csvName = signal('');
  protected readonly csvFileError = signal('');
  protected readonly csvErrors = signal<CsvRowError[]>([]);
  protected readonly csvPreview = signal<CreateUserRequest[] | null>(null);

  protected readonly userActions = userActions;
  protected readonly actionLabel = actionLabel;
  protected readonly stateLabel = stateLabel;
  protected readonly roleSummary = roleSummary;
  protected readonly typeLabel = typeLabel;

  constructor() {
    this.title.setTitle('Správa používateľov');
    void this.load();
  }

  private async load(): Promise<void> {
    try {
      this.users.set(await firstValueFrom(this.api.listUsers()));
    } catch (e) {
      this.error.set(apiErrorMessage(e));
    } finally {
      this.loading.set(false);
    }
  }

  protected async create(): Promise<void> {
    this.formError.set('');
    const uErr = validateUsername(this.username);
    if (uErr) {
      this.formError.set(uErr);
      return;
    }
    this.busy.set(true);
    try {
      const created = await firstValueFrom(this.api.createUsers([{ username: this.username }]));
      this.tokens.set(created.map((c) => ({ username: c.username, token: c.activation_token })));
      this.username = '';
      await this.load();
    } catch (e) {
      this.formError.set(apiErrorMessage(e));
    } finally {
      this.busy.set(false);
    }
  }

  /** Parse + validate the picked csv; on success stage the rows as a preview (no request yet). */
  protected async onCsvFile(event: Event): Promise<void> {
    const input = event.target as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    const text = await file.text();
    input.value = ''; // allow re-picking the same file
    const res = parseUserCsv(text);
    this.csvName.set(file.name);
    this.csvFileError.set(res.fileError ? `${file.name}: ${res.fileError}` : '');
    this.csvErrors.set(res.errors);
    this.csvPreview.set(res.fileError || res.errors.length > 0 ? null : res.users);
  }

  protected clearCsv(): void {
    this.csvName.set('');
    this.csvFileError.set('');
    this.csvErrors.set([]);
    this.csvPreview.set(null);
  }

  /**
   * One bulk POST /api/users with the previewed rows (all-or-nothing server-side). On a 422
   * the per-row `errors` map back onto the preview rows (server row = 1-based list index).
   */
  protected async confirmCsvImport(): Promise<void> {
    const rows = this.csvPreview();
    if (!rows || rows.length === 0) return;
    this.busy.set(true);
    this.csvErrors.set([]);
    try {
      const created = await firstValueFrom(this.api.createUsers(rows));
      this.tokens.set(created.map((c) => ({ username: c.username, token: c.activation_token })));
      this.clearCsv();
      await this.load();
    } catch (e) {
      this.formError.set(apiErrorMessage(e));
      this.csvErrors.set(apiRowErrors(e));
    } finally {
      this.busy.set(false);
    }
  }

  protected downloadTemplate(): void {
    downloadTextFile('users-template.csv', USER_CSV_TEMPLATE, 'text/csv');
  }

  protected async runAction(u: UserRow, action: UserAction): Promise<void> {
    this.error.set('');
    this.tokens.set([]);
    try {
      if (action === 'activation-token') {
        const res = await firstValueFrom(this.api.activationToken(u.id));
        this.tokens.set([{ username: u.username, token: res.activation_token }]);
      } else {
        await firstValueFrom(this.api.userAction(u.id, action));
      }
      await this.load();
    } catch (e) {
      this.error.set(apiErrorMessage(e));
    }
  }
}
