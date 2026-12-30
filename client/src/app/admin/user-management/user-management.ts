// Admin user-management page (docs/007-user-mgmt): user table with per-state actions,
// create-user form ({username, type} only — roles are assigned on the role-mapping
// page via PUT), issued activation tokens shown to the admin (handed over
// out-of-band — no email yet). Route: /admin/user-management (adminGuard).
// View-model logic lives in user-management-view.ts.
import { Component, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { RouterLink } from '@angular/router';
import { Title } from '@angular/platform-browser';
import { firstValueFrom } from 'rxjs';
import { ApiService, apiErrorMessage } from '../../core/api.service';
import type { UserAction, UserRow, UserType } from '../../core/api.models';
import { validateUsername } from '../../core/pure';
import {
  actionLabel,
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
  /** Last issued activation token (shown so the admin can hand it to the user). */
  protected readonly token = signal('');
  protected readonly busy = signal(false);

  // create form: {username, type} only — role/pos assignment happens on the role-mapping page
  protected username = '';
  protected userType: UserType = 'competition_official';
  protected readonly formError = signal('');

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
      await firstValueFrom(this.api.createUser({ username: this.username, type: this.userType }));
      this.username = '';
      await this.load();
    } catch (e) {
      this.formError.set(apiErrorMessage(e));
    } finally {
      this.busy.set(false);
    }
  }

  protected async runAction(u: UserRow, action: UserAction): Promise<void> {
    this.error.set('');
    this.token.set('');
    try {
      if (action === 'activation-token') {
        const res = await firstValueFrom(this.api.activationToken(u.id));
        this.token.set(res.activation_token);
      } else {
        await firstValueFrom(this.api.userAction(u.id, action));
      }
      await this.load();
    } catch (e) {
      this.error.set(apiErrorMessage(e));
    }
  }
}
