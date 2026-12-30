// Account page (docs/009 (f), docs/010): /account, guarded by authGuard.
// - "Prihlásenie a kontaktné údaje" (docs/010): edit own username + pii_contact via
//   PUT /api/me; 200 returns the updated me, pushed into the shared MeStore so the global
//   auth bar shows the new username immediately. A username change keeps the session
//   (cookie = user id + password fingerprint); 409 = username taken by another user.
// - "Zmena hesla" (docs/009): requires the old password + a confirmation
//   (server: POST /api/me/password). The form warns that a successful change logs the
//   user out (all sessions invalidated server-side via the cookie fingerprint); on 204
//   the client also clears the cookie and redirects to /login.
import { HttpErrorResponse } from '@angular/common/http';
import { Component, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { Router, RouterLink } from '@angular/router';
import { Title } from '@angular/platform-browser';
import { firstValueFrom } from 'rxjs';
import { ApiService, apiErrorMessage } from '../core/api.service';
import type { MeResponse } from '../core/api.models';
import { MeStore } from '../core/me.store';
import {
  CONTACT_FIELDS,
  CONTACT_FIELD_LABEL,
  changePasswordFormError,
  contactIsEmpty,
  contactToStrings,
  stringsToContact,
  validateContact,
  validateUsername,
  type ContactField,
} from '../core/pure';

@Component({
  selector: 'app-account',
  imports: [FormsModule, RouterLink],
  templateUrl: './account.html',
})
export class Account {
  private readonly api = inject(ApiService);
  private readonly router = inject(Router);
  private readonly title = inject(Title);
  private readonly meStore = inject(MeStore);

  protected readonly me = this.meStore.me;
  protected readonly contactFields = CONTACT_FIELDS;
  protected readonly contactFieldLabel = CONTACT_FIELD_LABEL;

  // profile form (docs/010): inputs are READONLY until "Upraviť" switches to edit mode
  protected username = '';
  protected contactForm: Record<ContactField, string> = contactToStrings(null);
  protected readonly editing = signal(false);
  protected readonly profileError = signal('');
  protected readonly profileSaved = signal(false);
  protected readonly profileBusy = signal(false);

  // password form (docs/009)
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
    await this.meStore.reload();
    const m: MeResponse | null = this.me();
    if (m) {
      this.username = m.username;
      this.contactForm = contactToStrings(m.contact);
    }
  }

  /** "Upraviť": enable editing of the (readonly) profile inputs. */
  protected startEdit(): void {
    this.profileError.set('');
    this.profileSaved.set(false);
    this.editing.set(true);
  }

  /** "Zrušiť": discard the edits (reset the form from /api/me) and leave edit mode. */
  protected cancelEdit(): void {
    const m: MeResponse | null = this.me();
    if (m) {
      this.username = m.username;
      this.contactForm = contactToStrings(m.contact);
    }
    this.profileError.set('');
    this.editing.set(false);
  }

  /** Save username + contact via PUT /api/me (docs/010); success leaves edit mode. */
  protected async saveProfile(): Promise<void> {
    if (!this.editing()) return; // the form is readonly outside edit mode
    const username = this.username.trim();
    const uErr = validateUsername(username);
    const contact = stringsToContact(this.contactForm);
    const cErr = validateContact(contact);
    if (uErr || cErr) {
      this.profileError.set(uErr ?? cErr?.message ?? '');
      return;
    }
    this.profileBusy.set(true);
    this.profileError.set('');
    this.profileSaved.set(false);
    try {
      const updated = await firstValueFrom(
        this.api.updateMe({
          username,
          contact: contactIsEmpty(contact) ? null : contact,
        }),
      );
      this.meStore.me.set(updated); // auth bar shows the new username immediately
      this.contactForm = contactToStrings(updated.contact);
      this.profileSaved.set(true);
      this.editing.set(false);
    } catch (e) {
      this.profileError.set(
        e instanceof HttpErrorResponse && e.status === 409
          ? 'Používateľské meno je už obsadené.'
          : apiErrorMessage(e),
      );
    } finally {
      this.profileBusy.set(false);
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
