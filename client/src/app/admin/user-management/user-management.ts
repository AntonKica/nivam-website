// Admin user-management page (docs/007-user-mgmt, docs/008-csv-import): user table with
// per-state actions; ONE create form (docs/008) — an editable list of username rows
// (add/remove/edit in place), CSV import fills the SAME rows, and one submit posts the
// whole list to POST /api/users (201 returns each created user with its activation
// token; 422 per-row errors map back onto the rows). Every created user is
// type=competition_official, state=pending_activation; roles are assigned on the
// role-mapping page via PUT /api/role-mapping. Issued activation tokens are shown to the
// admin (handed over out-of-band — no email yet).
// Route: /admin/user-management (adminGuard). View-model logic in user-management-view.ts.
import { Component, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { RouterLink } from '@angular/router';
import { Title } from '@angular/platform-browser';
import { firstValueFrom } from 'rxjs';
import { ApiService, apiErrorMessage, apiRowErrors } from '../../core/api.service';
import type { CreateUserRequest, UserAction, UserRow } from '../../core/api.models';
import { downloadTextFile } from '../../core/download';
import {
  CONTACT_FIELDS,
  CONTACT_FIELD_LABEL,
  contactSummary,
  emptyContact,
  type CsvRowError,
} from '../../core/pure';
import {
  USER_CSV_TEMPLATE,
  actionLabel,
  parseUserCsv,
  roleSummary,
  rowsToCreateRequests,
  stateLabel,
  typeLabel,
  userActions,
  validateUserRows,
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

  /**
   * The single create form: an editable list of rows (plain property for ngModel) —
   * username plus the optional contact fields (docs/010, filled by the CSV import).
   */
  protected rows: CreateUserRequest[] = [{ username: '', contact: emptyContact() }];
  /** Per-row errors of the create form (row = 1-based list index, same as server 422 rows). */
  protected readonly rowErrors = signal<CsvRowError[]>([]);
  protected readonly formError = signal('');

  // csv import state (fills `rows`; the whole file is rejected on any error)
  protected readonly csvName = signal('');
  protected readonly csvFileError = signal('');
  protected readonly csvErrors = signal<CsvRowError[]>([]);

  protected readonly userActions = userActions;
  protected readonly actionLabel = actionLabel;
  protected readonly stateLabel = stateLabel;
  protected readonly roleSummary = roleSummary;
  protected readonly typeLabel = typeLabel;
  protected readonly contactSummary = contactSummary;
  protected readonly contactFields = CONTACT_FIELDS;
  protected readonly contactFieldLabel = CONTACT_FIELD_LABEL;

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

  protected addRow(): void {
    this.rows = [...this.rows, { username: '', contact: emptyContact() }];
  }

  protected removeRow(index: number): void {
    if (this.rows.length <= 1) return; // keep at least one row
    this.rows = this.rows.filter((_, i) => i !== index);
  }

  /** Error message for form row `index` (1-based row number in `rowErrors`). */
  protected rowError(index: number): string {
    return this.rowErrors().find((e) => e.row === index + 1)?.message ?? '';
  }

  /**
   * One bulk POST /api/users with ALL rows (all-or-nothing server-side). Client-side row
   * validation runs first; on a server 422 the per-row `errors` (row = 1-based list
   * index) map back onto the rows.
   */
  protected async submit(): Promise<void> {
    this.formError.set('');
    this.csvFileError.set('');
    this.csvErrors.set([]);
    const errs = validateUserRows(this.rows);
    if (errs.length > 0) {
      this.rowErrors.set(errs);
      return;
    }
    this.rowErrors.set([]);
    this.busy.set(true);
    try {
      const created = await firstValueFrom(this.api.createUsers(rowsToCreateRequests(this.rows)));
      this.tokens.set(created.map((c) => ({ username: c.username, token: c.activation_token })));
      this.rows = [{ username: '', contact: emptyContact() }];
      this.csvName.set('');
      await this.load();
    } catch (e) {
      this.formError.set(apiErrorMessage(e));
      this.rowErrors.set(apiRowErrors(e));
    } finally {
      this.busy.set(false);
    }
  }

  /**
   * Parse + validate the picked csv (header must contain `username`; per-row errors
   * reject the whole file). On success the parsed rows FILL the create form — no request
   * yet, the admin can still edit and then submit via the single form button.
   */
  protected async onCsvFile(event: Event): Promise<void> {
    const input = event.target as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    const text = await file.text();
    input.value = ''; // allow re-picking the same file
    const res = parseUserCsv(text);
    const ok = !res.fileError && res.errors.length === 0;
    this.csvName.set(ok ? file.name : '');
    this.csvFileError.set(res.fileError ? `${file.name}: ${res.fileError}` : '');
    this.csvErrors.set(res.errors);
    if (ok) {
      this.rows = res.users.map((u) => ({
        username: u.username,
        contact: u.contact ?? emptyContact(),
      }));
      this.rowErrors.set([]);
      this.formError.set('');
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
