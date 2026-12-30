// Account page (docs/009 (f)): /account, guarded by authGuard. Change password requires
// the old password + a confirmation (server: POST /api/me/password). The form warns that a
// successful change logs the user out (all sessions are invalidated server-side via the
// cookie fingerprint); on 204 the client also clears the cookie and redirects to /login.
import { HttpErrorResponse } from '@angular/common/http';
import { Component, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { Router, RouterLink } from '@angular/router';
import { Title } from '@angular/platform-browser';
import { firstValueFrom } from 'rxjs';
import { ApiService, apiErrorMessage } from '../core/api.service';
import type { MeResponse } from '../core/api.models';
import { changePasswordFormError } from '../core/pure';

@Component({
  selector: 'app-account',
  imports: [FormsModule, RouterLink],
  templateUrl: './account.html',
})
export class Account {
  private readonly api = inject(ApiService);
  private readonly router = inject(Router);
  private readonly title = inject(Title);

  protected readonly me = signal<MeResponse | null>(null);
  protected oldPassword = '';
  protected newPassword = '';
  protected confirm = '';
  protected readonly error = signal('');
  protected readonly busy = signal(false);

  constructor() {
    this.title.setTitle('Konto');
    void this.load();
  }

  private async load(): Promise<void> {
    try {
      this.me.set(await firstValueFrom(this.api.me()));
    } catch {
      // authGuard already redirected; nothing to show
    }
  }

  protected async submit(): Promise<void> {
    const formError = changePasswordFormError(this.newPassword, this.confirm);
    if (formError) {
      this.error.set(formError);
      return;
    }
    this.busy.set(true);
    this.error.set('');
    try {
      await firstValueFrom(
        this.api.changePassword({
          old_password: this.oldPassword,
          new_password: this.newPassword,
          confirm_new_password: this.confirm,
        }),
      );
      // sessions are invalid server-side; clear the cookie client-side and go to /login
      try {
        await firstValueFrom(this.api.logout());
      } catch {
        // cookie may already be rejected — fine
      }
      await this.router.navigate(['/login']);
    } catch (e) {
      this.error.set(
        e instanceof HttpErrorResponse && e.status === 401
          ? 'Nesprávne pôvodné heslo.'
          : apiErrorMessage(e),
      );
    } finally {
      this.busy.set(false);
    }
  }
}
