// /logout route (docs/009): calls POST /api/logout (clears the session cookie), then
// redirects to /login.
import { Component, OnInit, inject } from '@angular/core';
import { Router } from '@angular/router';
import { firstValueFrom } from 'rxjs';
import { ApiService } from '../core/api.service';

@Component({
  selector: 'app-logout',
  template: '<p>Odhlasovanie…</p>',
})
export class Logout implements OnInit {
  private readonly api = inject(ApiService);
  private readonly router = inject(Router);

  ngOnInit(): void {
    void this.run();
  }

  private async run(): Promise<void> {
    try {
      await firstValueFrom(this.api.logout());
    } catch {
      // proceed to /login anyway — the session may already be invalid
    }
    await this.router.navigate(['/login']);
  }
}
