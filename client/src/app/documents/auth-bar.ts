// Auth top bar (legacy: Alpine 'auth' on both documents pages).
// Session = signed nivam_session cookie, handled by the browser; /api/me
// resolves it on load. 401 on login -> "Nesprávne meno alebo heslo."
import { HttpErrorResponse } from '@angular/common/http';
import { Component, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { RouterLink } from '@angular/router';
import { firstValueFrom } from 'rxjs';
import { ApiService, apiErrorMessage } from '../core/api.service';
import { isAdmin } from '../core/pure';

@Component({
  selector: 'app-auth-bar',
  imports: [FormsModule, RouterLink],
  templateUrl: './auth-bar.html',
  styleUrl: './auth-bar.css',
})
export class AuthBar {
  private readonly api = inject(ApiService);

  protected readonly user = signal<string | null>(null);
  protected readonly admin = signal(false);
  protected readonly showForm = signal(false);
  protected readonly error = signal('');
  protected readonly busy = signal(false);
  protected username = '';
  protected password = '';

  constructor() {
    void this.load();
  }

  private async load(): Promise<void> {
    try {
      const me = await firstValueFrom(this.api.me());
      this.user.set(me.username);
      this.admin.set(isAdmin(me.roles));
    } catch {
      /* stay logged out */
    }
  }

  protected toggleForm(): void {
    this.showForm.update((v) => !v);
  }

  protected async login(): Promise<void> {
    this.busy.set(true);
    this.error.set('');
    try {
      const res = await firstValueFrom(this.api.login(this.username, this.password));
      this.user.set(res.username);
      this.showForm.set(false);
      this.password = '';
    } catch (e) {
      this.error.set(
        e instanceof HttpErrorResponse && e.status === 401
          ? 'Nesprávne meno alebo heslo.'
          : 'Chyba pri prihlasovaní: ' + apiErrorMessage(e),
      );
    } finally {
      this.busy.set(false);
    }
  }

  protected async logout(): Promise<void> {
    await firstValueFrom(this.api.logout());
    this.user.set(null);
    this.admin.set(false);
    this.showForm.set(false);
  }
}
