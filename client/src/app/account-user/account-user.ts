// Read-only profile page /account/:id (docs/010), guarded by authGuard (401 → /login;
// the server allows only the administrator or the account owner — GET /api/users/{id}
// answers 403 otherwise, 404 for unknown/removed). If the profile is the logged-in user's
// own, an "Upraviť svoje údaje" link points to the editable /account page.
import { Location } from '@angular/common';
import { HttpErrorResponse } from '@angular/common/http';
import { Component, inject, signal } from '@angular/core';
import { ActivatedRoute, RouterLink } from '@angular/router';
import { Title } from '@angular/platform-browser';
import { firstValueFrom } from 'rxjs';
import { ApiService, apiErrorMessage } from '../core/api.service';
import type { UserRow } from '../core/api.models';
import { CONTACT_FIELDS, CONTACT_FIELD_LABEL, roleText, typeLabel } from '../core/pure';
import { stateLabel } from '../admin/user-management/user-management-view';

@Component({
  selector: 'app-account-user',
  imports: [RouterLink],
  templateUrl: './account-user.html',
})
export class AccountUser {
  private readonly api = inject(ApiService);
  private readonly route = inject(ActivatedRoute);
  private readonly title = inject(Title);
  private readonly location = inject(Location);

  protected readonly loading = signal(true);
  protected readonly error = signal('');
  protected readonly user = signal<UserRow | null>(null);
  protected readonly isSelf = signal(false);

  protected readonly contactFields = CONTACT_FIELDS;
  protected readonly contactFieldLabel = CONTACT_FIELD_LABEL;
  protected readonly typeLabel = typeLabel;
  protected readonly stateLabel = stateLabel;
  protected readonly roleText = roleText;

  constructor() {
    this.title.setTitle('Používateľ');
    const id = Number(this.route.snapshot.paramMap.get('id'));
    void this.load(id);
  }

  private async load(id: number): Promise<void> {
    if (!Number.isInteger(id) || id <= 0) {
      this.error.set('Neplatné ID používateľa.');
      this.loading.set(false);
      return;
    }
    try {
      const [u, me] = await Promise.all([
        firstValueFrom(this.api.getUser(id)),
        firstValueFrom(this.api.me()),
      ]);
      this.user.set(u);
      this.isSelf.set(me.id === u.id);
    } catch (e) {
      if (e instanceof HttpErrorResponse && e.status === 403) {
        this.error.set('Nemáte oprávnenie zobraziť tento účet.');
      } else if (e instanceof HttpErrorResponse && e.status === 404) {
        this.error.set('Používateľ neexistuje.');
      } else {
        this.error.set(apiErrorMessage(e));
      }
    } finally {
      this.loading.set(false);
    }
  }

  protected back(): void {
    this.location.back();
  }
}
