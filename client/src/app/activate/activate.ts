// Anonymous activation page (docs/007-user-mgmt): /activate/:token — checks the token
// (GET), then sets the password (POST) which activates the account; afterwards the auth
// bar is shown for login. Route: /activate/:token.
import { Component, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { ActivatedRoute } from '@angular/router';
import { Title } from '@angular/platform-browser';
import { firstValueFrom } from 'rxjs';
import { ApiService, apiErrorMessage } from '../core/api.service';
import { AuthBar } from '../documents/auth-bar';
import { activationFormError } from './activate-view';

@Component({
  selector: 'app-activate',
  imports: [FormsModule, AuthBar],
  templateUrl: './activate.html',
})
export class Activate {
  private readonly route = inject(ActivatedRoute);
  private readonly api = inject(ApiService);
  private readonly title = inject(Title);

  protected readonly phase = signal<'loading' | 'ok' | 'bad' | 'done'>('loading');
  protected readonly username = signal('');
  protected password = '';
  protected confirm = '';
  protected readonly error = signal('');
  protected readonly busy = signal(false);

  private readonly token: string;

  constructor() {
    this.title.setTitle('Aktivácia účtu');
    this.token = this.route.snapshot.paramMap.get('token') ?? '';
    void this.check();
  }

  private async check(): Promise<void> {
    try {
      const info = await firstValueFrom(this.api.activationGet(this.token));
      this.username.set(info.username);
      this.phase.set('ok');
    } catch {
      // unknown / expired / already used — indistinguishable by design (API 404s all)
      this.phase.set('bad');
    }
  }

  protected async submit(): Promise<void> {
    const formError = activationFormError(this.password, this.confirm);
    if (formError) {
      this.error.set(formError);
      return;
    }
    this.busy.set(true);
    this.error.set('');
    try {
      await firstValueFrom(this.api.activationPost(this.token, { password: this.password }));
      this.phase.set('done');
    } catch (e) {
      this.error.set(apiErrorMessage(e));
    } finally {
      this.busy.set(false);
    }
  }
}
