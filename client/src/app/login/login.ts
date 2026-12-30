// Dedicated login page (docs/009 (d)): /login. On success navigates to the `redirect`
// query param (set by the guards) or '/'. If already logged in, goes to '/' and IGNORES
// `redirect` — otherwise a logged-in non-admin could loop between /admin/* and /login.
import { HttpErrorResponse } from '@angular/common/http';
import { Component, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { ActivatedRoute, Router } from '@angular/router';
import { Title } from '@angular/platform-browser';
import { firstValueFrom } from 'rxjs';
import { ApiService, apiErrorMessage } from '../core/api.service';
import { safeRedirect } from '../core/pure';

@Component({
  selector: 'app-login',
  imports: [FormsModule],
  templateUrl: './login.html',
})
export class Login {
  private readonly api = inject(ApiService);
  private readonly router = inject(Router);
  private readonly route = inject(ActivatedRoute);
  private readonly title = inject(Title);

  protected username = '';
  protected password = '';
  protected readonly error = signal('');
  protected readonly busy = signal(false);

  constructor() {
    this.title.setTitle('Prihlásenie');
    void this.redirectIfLoggedIn();
  }

  private async redirectIfLoggedIn(): Promise<void> {
    try {
      await firstValueFrom(this.api.me());
      await this.router.navigate(['/']);
    } catch {
      // not logged in — stay on the login form
    }
  }

  protected async submit(): Promise<void> {
    this.busy.set(true);
    this.error.set('');
    try {
      await firstValueFrom(this.api.login(this.username, this.password));
      this.password = '';
      const redirect = safeRedirect(this.route.snapshot.queryParamMap.get('redirect'));
      await this.router.navigateByUrl(redirect);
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
}
