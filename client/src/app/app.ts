import { Component, signal } from '@angular/core';
import { RouterOutlet } from '@angular/router';
import { AuthBar } from './core/auth-bar';
import { CLIENT_BUILD } from './core/version';

@Component({
  imports: [RouterOutlet, AuthBar],
  selector: 'app-root',
  styleUrl: './app.css',
  templateUrl: './app.html',
})
export class App {
  protected readonly title = signal('nivam-client');
  /** Generated at build time (scripts/gen-version.mjs), shown in the footer. */
  protected readonly build = CLIENT_BUILD;
}
