// Typed client for the /api contract (routes: api/src/app.rs::build_app).
// Relative URLs: same origin in prod (nginx proxies /api), `ng serve` uses
// client/proxy.conf.json. Session auth is the signed nivam_session cookie,
// sent automatically on same-origin requests — no withCredentials needed.
import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { Observable } from 'rxjs';
import type {
  ActivateRequest,
  ActivationInfo,
  ActivationTokenResponse,
  CodeNameRow,
  ChangePasswordRequest,
  CreateUserRequest,
  CreatedUserResponse,
  DocumentDelete,
  DocumentRow,
  HealthResponse,
  LoginResponse,
  MeResponse,
  PodkladyResponse,
  PosCategoryRow,
  PosRow,
  RoleMappingRequest,
  RoleMappingResponse,
  RoundInfo,
  RoundInfoListRow,
  RoundInfoUpdate,
  RoundRow,
  SubmitResponse,
  TerminovnikResponse,
  TimelineEntry,
  UpdateMeRequest,
  UserAction,
  UserRow,
} from './api.models';
import { buildSubmitFormData, type SubmitEntry } from './api-wire';

export { apiErrorMessage, apiRowErrors, buildSubmitFormData } from './api-wire';
export type { SubmitEntry } from './api-wire';

const enc = encodeURIComponent;

@Injectable({ providedIn: 'root' })
export class ApiService {
  private readonly http = inject(HttpClient);

  health(): Observable<HealthResponse> {
    return this.http.get<HealthResponse>('/api/health');
  }

  login(username: string, password: string): Observable<LoginResponse> {
    return this.http.post<LoginResponse>('/api/login', {
      username,
      password_hash: password,
    });
  }

  logout(): Observable<void> {
    return this.http.request<void>('POST', '/api/logout');
  }

  me(): Observable<MeResponse> {
    return this.http.get<MeResponse>('/api/me');
  }

  /**
   * Update the logged-in user's own username + contact (docs/010, /account page):
   * PUT /api/me → 200 with the updated MeResponse. Sessions stay valid on a username
   * change (cookie = user id + password fingerprint).
   */
  updateMe(req: UpdateMeRequest): Observable<MeResponse> {
    return this.http.put<MeResponse>('/api/me', req);
  }

  /**
   * Read-only profile for /account/{id} (docs/010): server allows administrator or the
   * user themself (403 otherwise, 404 for unknown/removed).
   */
  getUser(id: number): Observable<UserRow> {
    return this.http.get<UserRow>(`/api/users/${id}`);
  }

  /** Change the logged-in user's password (docs/009): 204; all sessions invalidated server-side. */
  changePassword(req: ChangePasswordRequest): Observable<void> {
    return this.http.post<void>('/api/me/password', req);
  }

  terminovnik(): Observable<TerminovnikResponse> {
    return this.http.get<TerminovnikResponse>('/api/terminovnik');
  }

  podklady(pos: string, round: string, category: string): Observable<PodkladyResponse> {
    return this.http.get<PodkladyResponse>(
      `/api/podklady/${enc(pos)}/${enc(round)}/${enc(category)}`,
    );
  }

  enumPos(): Observable<PosRow[]> {
    return this.http.get<PosRow[]>('/api/enum/pos');
  }

  enumRound(): Observable<RoundRow[]> {
    return this.http.get<RoundRow[]>('/api/enum/round');
  }

  enumDocumentParts(): Observable<CodeNameRow[]> {
    return this.http.get<CodeNameRow[]>('/api/enum/competition-document-part');
  }

  enumDocumentTypes(): Observable<CodeNameRow[]> {
    return this.http.get<CodeNameRow[]>('/api/enum/competition-document-type');
  }

  enumPosCategories(): Observable<PosCategoryRow[]> {
    return this.http.get<PosCategoryRow[]>('/api/enum/pos-category');
  }

  private docUrl(pos: string, round: string, category: string): string {
    return `/api/document/${enc(pos)}/${enc(round)}/${enc(category)}`;
  }

  documentList(pos: string, round: string, category: string): Observable<DocumentRow[]> {
    return this.http.get<DocumentRow[]>(this.docUrl(pos, round, category));
  }

  documentSubmit(
    pos: string,
    round: string,
    category: string,
    entries: SubmitEntry[],
  ): Observable<SubmitResponse> {
    return this.http.post<SubmitResponse>(
      `${this.docUrl(pos, round, category)}/submit`,
      buildSubmitFormData(entries),
    );
  }

  documentDelete(
    pos: string,
    round: string,
    category: string,
    doc: DocumentDelete,
  ): Observable<void> {
    return this.http.request<void>('DELETE', this.docUrl(pos, round, category), { body: doc });
  }

  roundInfoList(pos: string): Observable<RoundInfoListRow[]> {
    return this.http.get<RoundInfoListRow[]>(`/api/round-info/${enc(pos)}`);
  }

  roundInfoGet(pos: string, round: string, category: string): Observable<RoundInfo> {
    return this.http.get<RoundInfo>(`/api/round-info/${enc(pos)}/${enc(round)}/${enc(category)}`);
  }

  roundInfoUpdate(
    pos: string,
    round: string,
    category: string,
    update: RoundInfoUpdate,
  ): Observable<RoundInfo> {
    return this.http.post<RoundInfo>(
      `/api/round-info/${enc(pos)}/${enc(round)}/${enc(category)}`,
      update,
    );
  }

  timeline(): Observable<TimelineEntry[]> {
    return this.http.get<TimelineEntry[]>('/api/timeline');
  }

  // --- user management (docs/007-user-mgmt); /api/users* are admin-only on the server ---

  listUsers(): Observable<UserRow[]> {
    return this.http.get<UserRow[]>('/api/users');
  }

  /**
   * Bulk-create users (docs/008): body is a LIST of {username}; 201 returns the list of
   * created users, each with a fresh `activation_token`. Single tx server-side —
   * either all rows are created or none (422 carries per-row `errors`).
   */
  createUsers(reqs: CreateUserRequest[]): Observable<CreatedUserResponse[]> {
    return this.http.post<CreatedUserResponse[]>('/api/users', reqs);
  }

  /**
   * Replace the COMPLETE role mapping of ALL poses atomically (docs/008, RFC 9110 PUT on
   * the collection; single tx on the server). Poses not listed in the body are emptied.
   */
  updateRoleMapping(req: RoleMappingRequest): Observable<RoleMappingResponse> {
    return this.http.put<RoleMappingResponse>('/api/role-mapping', req);
  }

  userAction(id: number, action: Exclude<UserAction, 'activation-token'>): Observable<UserRow> {
    return this.http.post<UserRow>(`/api/users/${id}/${action}`, {});
  }

  activationToken(id: number): Observable<ActivationTokenResponse> {
    return this.http.post<ActivationTokenResponse>(`/api/users/${id}/activation-token`, {});
  }

  /** Anonymous: check an activation token; 404 = unknown/expired/used. */
  activationGet(token: string): Observable<ActivationInfo> {
    return this.http.get<ActivationInfo>(`/api/activation/${enc(token)}`);
  }

  /** Anonymous: set the password and activate the account (201). */
  activationPost(token: string, req: ActivateRequest): Observable<ActivationInfo> {
    return this.http.post<ActivationInfo>(`/api/activation/${enc(token)}`, req);
  }
}
