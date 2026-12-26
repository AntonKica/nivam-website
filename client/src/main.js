import Alpine from 'alpinejs';
import 'htmx.org';
import * as pure from './pure.js';

window.Alpine = Alpine;

// Terminovnik table. The API returns unresolved enum codes; labels are
// resolved here via /api/enum/pos and /api/enum/round.
// Rows are flattened so the template needs no multi-root fragments.
const ROUND_ORDER = ['dk', 'sk', 'ok', 'kk', 'ck'];

Alpine.data('terminovnik', () => ({
  rounds: [],
  rows: [],
  loading: true,
  error: '',
  async init() {
    try {
      const [tRes, posRes, roundRes] = await Promise.all([
        fetch('/api/terminovnik'),
        fetch('/api/enum/pos'),
        fetch('/api/enum/round'),
      ]);
      if (!tRes.ok || !posRes.ok || !roundRes.ok) throw new Error('HTTP error');
      const data = await tRes.json();
      const poses = await posRes.json();
      const roundsAll = await roundRes.json();

      this.rounds = [...roundsAll]
        .sort((a, b) => {
          const ai = ROUND_ORDER.indexOf(a.code);
          const bi = ROUND_ORDER.indexOf(b.code);
          return (ai < 0 ? 99 : ai) - (bi < 0 ? 99 : bi) || a.code.localeCompare(b.code);
        })
        .map(r => ({
          code: r.code,
          label: r.name.charAt(0).toUpperCase() + r.name.slice(1),
        }));

      const posByCode = Object.fromEntries(poses.map(p => [p.code, p]));
      const rows = [];
      for (const g of data.groups) {
        const pos = posByCode[g.pos_code] || { name: g.pos_code, volume: '' };
        rows.push({
          kind: 'pos',
          key: 'pos|' + g.pos_code,
          pos_code: g.pos_code,
          title: `${pos.name} – ${pos.volume}. ročník`,
          cells: this.rounds.map(r => ({ round_code: r.code })),
        });
        for (const c of g.categories) {
          const byRound = Object.fromEntries(c.cells.map(cell => [cell.round_code, cell]));
          const cells = this.rounds.map(r => byRound[r.code] || {
            round_code: r.code, text: '', href: '', received_on: null, distributed_on: null,
          });
          const cc = c.category_code;
          rows.push({
            kind: 'cat',
            key: g.pos_code + '|' + cc,
            label: cc.length > 1 ? `Kategórie ${cc}` : `Kategória ${cc}`,
            cells,
          });
        }
      }
      this.rows = rows;
    } catch (e) {
      this.error = String(e);
    } finally {
      this.loading = false;
    }
  },

  cellLabel(c) {
    if (!c.text && !c.received_on && !c.distributed_on) return '';
    return `${c.text} [${c.received_on ? 'P' : '-'}${c.distributed_on ? 'D' : '-'}]`;
  },

  cellTitle(c) {
    return `Prijaté: ${c.received_on || '-'}\nDistribuované: ${c.distributed_on || '-'}`;
  },
}));

// Detail page: /podklady/:pos/:round/:category
Alpine.data('podklady', () => ({
  data: null,
  info: null,
  loading: true,
  error: '',
  context: { pos: '', round: '', category: '' },
  async init() {
    const parts = window.location.pathname.split('/').filter(Boolean).map(decodeURIComponent);
    // parts = ['podklady', pos, round, category]
    if (parts.length !== 4 || parts[0] !== 'podklady') {
      this.error = 'Neplatná adresa';
      this.loading = false;
      return;
    }
    const [, pos, round, cat] = parts;
    this.context = { pos, round, category: cat };
    try {
      const [res, infoRes] = await Promise.all([
        fetch(`/api/podklady/${pos}/${round}/${cat}`),
        fetch(`/api/round-info/${pos}/${round}/${cat}`),
      ]);
      if (res.status === 404) throw new Error('Neexistuje');
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      this.data = await res.json();
      this.info = infoRes.ok ? await infoRes.json() : null;
    } catch (e) {
      this.error = String(e);
    } finally {
      this.loading = false;
    }
  },
}));

// Documents page: /documents/:pos/:round/:category
// Filename regex (built from enum codes) prefills the metadata columns.
Alpine.data('documents', () => ({
  context: { pos: '', round: '', category: '' },
  posInfo: null,
  roundCodes: [],
  partCodes: [],
  typeCodes: [],
  categoryDocs: [],
  categoryDocCode: '',
  submitted: [],
  entries: [],
  message: '',
  roundInfo: null,
  riEdit: { received_on: '', distributed_on: '' },
  riMessage: '',
  uidSeq: 0,
  filenameRx: null,

  async init() {
    const parts = window.location.pathname.split('/').filter(Boolean).map(decodeURIComponent);
    // parts = ['documents', pos, round, category]
    if (parts.length !== 4 || parts[0] !== 'documents') {
      this.message = 'Neplatná adresa';
      return;
    }
    [, this.context.pos, this.context.round, this.context.category] = parts;

    const api = `/api/document/${this.context.pos}/${this.context.round}/${this.context.category}`;
    const [posR, roundR, partR, typeR, catR, docR, infoR] = await Promise.all([
      fetch('/api/enum/pos'),
      fetch('/api/enum/round'),
      fetch('/api/enum/competition-document-part'),
      fetch('/api/enum/competition-document-type'),
      fetch('/api/enum/pos-category'),
      fetch(api),
      fetch(`/api/round-info/${this.context.pos}/${this.context.round}/${this.context.category}`),
    ]);
    const poses = await posR.json();
    this.roundCodes = await roundR.json();
    this.partCodes = await partR.json();
    this.typeCodes = await typeR.json();
    const allCats = await catR.json();
    this.posInfo = poses.find(p => p.code === this.context.pos) || null;
    this.submitted = docR.ok ? await docR.json() : [];
    if (infoR.ok) {
      this.roundInfo = await infoR.json();
      this.riEdit.received_on = this.toIso(this.roundInfo.received_on);
      this.riEdit.distributed_on = this.toIso(this.roundInfo.distributed_on || '');
    }

    // The filename carries category_code_document (may be '' e.g. ijso/ZaSŠ).
    this.categoryDocs = allCats.filter(c => c.pos_code === this.context.pos);
    const cur = this.categoryDocs.find(c => c.category_code === this.context.category);
    this.categoryDocCode = cur ? cur.category_code_document : this.context.category;

    this.filenameRx = pure.buildFilenameRx(poses, this.roundCodes, this.partCodes, this.typeCodes, this.categoryDocs);
  },

  get yy() { return pure.yyOf(); },

  get ctxInfo() {
    const p = this.posInfo;
    return 'súťaž: ' + (p ? p.name : this.context.pos) +
      ', skratka: ' + (p ? p.abbrev : '?') +
      ', ročník: ' + (p ? p.volume : '?') +
      ', kolo: ' + this.context.round +
      ', kategória: ' + this.context.category +
      ', šk. rok: 20' + this.yy;
  },

  /* ---------- filename parsing (prefills metadata) ---------- */
  parseFilename(name) { return pure.parseFilename(this.filenameRx, name); },

  extOf(name) { return pure.extOf(name); },

  /* ---------- acquisition ---------- */
  addFiles(ev) {
    const skipped = [];
    for (const file of ev.target.files) {
      const idKey = file.name + '|' + file.size + '|' + file.lastModified;
      if (this.entries.some(e => e.idKey === idKey)) { skipped.push(file.name); continue; }
      const p = this.parseFilename(file.name);
      this.entries.push({
        uid: ++this.uidSeq,
        idKey,
        file,
        name: file.name,
        parsed: p,
        attrs: p
          ? { part: p.part, type: p.type, is_hungarian: p.is_hungarian, ext: p.ext }
          : { part: '', type: '', is_hungarian: false, ext: this.extOf(file.name) },
      });
    }
    this.message = skipped.length ? 'Preskočené (už pridané): ' + skipped.join(', ') : '';
    ev.target.value = '';
  },

  remove(uid) { this.entries = this.entries.filter(e => e.uid !== uid); },
  clearAll() { this.entries = []; this.message = ''; },

  /* ---------- validation ---------- */
  keyOf(e) { return pure.entryKey(e.attrs, false); },

  existingKeys() { return pure.existingKeys(this.submitted, false); },

  duplicateKeys() { return pure.duplicateKeys(this.entries, false); },

  validate(e) {
    return pure.validateEntry(
      {
        posInfo: this.posInfo,
        round: this.context.round,
        yy: this.yy,
        expectedDocCode: () => this.categoryDocCode,
      },
      e, this.entries, this.submitted, false
    );
  },

  statusOf(e) {
    const v = this.validate(e);
    return v.errors.concat(v.warnings);
  },

  get canSubmit() {
    return this.entries.length > 0 && !this.entries.some(e => this.validate(e).errors.length > 0);
  },

  /* ---------- generated document name ---------- */
  nameFromAttrs(attrs) {
    return pure.nameFromAttrs(
      { posInfo: this.posInfo, round: this.context.round, yy: this.yy, categoryDocCode: this.categoryDocCode },
      attrs, false
    );
  },

  generatedName(e) { return this.nameFromAttrs(e.attrs); },
  docName(s) {
    return this.nameFromAttrs({
      part: s.document_part, type: s.document_type,
      is_hungarian: !!s.is_hungarian, ext: s.document_ext,
    });
  },

  partName(code) {
    const p = this.partCodes.find(x => x.code === code);
    return p ? p.name : code;
  },
  typeName(code) {
    const t = this.typeCodes.find(x => x.code === code);
    return t ? t.name : code;
  },

  /* ---------- round-info (stav odovzdania) ---------- */
  toIso(s) { return pure.toIso(s); },

  async saveRoundInfo() {
    if (!this.riEdit.received_on) {
      this.riMessage = 'Dátum odovzdania je povinný.';
      return;
    }
    const res = await fetch(
      `/api/round-info/${this.context.pos}/${this.context.round}/${this.context.category}`,
      {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          received_on: this.riEdit.received_on,
          distributed_on: this.riEdit.distributed_on || null,
        }),
      }
    );
    if (res.ok) {
      this.roundInfo = await res.json();
      this.riEdit.received_on = this.toIso(this.roundInfo.received_on);
      this.riEdit.distributed_on = this.toIso(this.roundInfo.distributed_on || '');
      this.riMessage = 'Uložené.';
    } else {
      this.riMessage = 'Chyba pri ukladaní: ' + res.status + ' ' + (await res.text());
    }
  },

  /* ---------- submission ---------- */
  async submitAll() {
    const fd = new FormData();
    this.entries.forEach(e => fd.append('files', e.file, e.name));
    fd.append('metadata', JSON.stringify(this.entries.map((e, i) => ({
      file_index: i,
      document_part: e.attrs.part || null,
      document_type: e.attrs.type,
      document_ext: e.attrs.ext,
      is_hungarian: e.attrs.is_hungarian,
    }))));
    const res = await fetch(
      `/api/document/${this.context.pos}/${this.context.round}/${this.context.category}/submit`,
      { method: 'POST', body: fd }
    );
    if (res.ok) {
      window.location.reload();
    } else {
      this.message = 'Chyba pri odosielaní: ' + res.status + ' ' + (await res.text());
    }
  },

  async deleteDoc(s) {
    const res = await fetch(
      `/api/document/${this.context.pos}/${this.context.round}/${this.context.category}`,
      {
        method: 'DELETE',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          document_part: s.document_part,
          document_type: s.document_type,
          document_ext: s.document_ext,
          is_hungarian: !!s.is_hungarian,
        }),
      }
    );
    if (res.ok) {
      this.submitted = this.submitted.filter(x =>
        !(x.document_part === s.document_part && x.document_type === s.document_type &&
          x.document_ext === s.document_ext && !!x.is_hungarian === !!s.is_hungarian));
      this.message = 'Vymazané: ' + this.docName(s);
    } else {
      this.message = 'Chyba pri mazaní: ' + res.status + ' ' + (await res.text());
    }
  },
}));

// Login bar (used on documents.html). Session lives in the signed
// nivam_session cookie; /api/me resolves it to a username on page load.
Alpine.data('auth', () => ({
  user: null,
  showForm: false,
  username: '',
  password: '',
  error: '',
  busy: false,

  async init() {
    try {
      const res = await fetch('/api/me');
      if (res.ok) this.user = (await res.json()).username;
    } catch (e) { /* stay logged out */ }
  },

  async login() {
    this.busy = true;
    this.error = '';
    try {
      const res = await fetch('/api/login', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ username: this.username, password_hash: this.password }),
      });
      if (res.ok) {
        this.user = (await res.json()).username;
        this.showForm = false;
        this.password = '';
      } else if (res.status === 401) {
        this.error = 'Nesprávne meno alebo heslo.';
      } else {
        this.error = 'Chyba pri prihlasovaní: ' + res.status;
      }
    } catch (e) {
      this.error = String(e);
    } finally {
      this.busy = false;
    }
  },

  async logout() {
    await fetch('/api/logout', { method: 'POST' });
    this.user = null;
    this.showForm = false;
  },
}));

// Round overview page: /podklady/:pos/:round — all categories of the round.
Alpine.data('podklady_round', () => ({
  context: { pos: '', round: '' },
  heading: '',
  rows: [],
  loading: true,
  error: '',

  async init() {
    const parts = window.location.pathname.split('/').filter(Boolean).map(decodeURIComponent);
    // parts = ['podklady', pos, round]
    if (parts.length !== 3 || parts[0] !== 'podklady') {
      this.error = 'Neplatná adresa';
      this.loading = false;
      return;
    }
    [, this.context.pos, this.context.round] = parts;
    try {
      const [posRes, roundRes, infoRes] = await Promise.all([
        fetch('/api/enum/pos'),
        fetch('/api/enum/round'),
        fetch(`/api/round-info/${this.context.pos}`),
      ]);
      if (!posRes.ok || !roundRes.ok || !infoRes.ok) throw new Error('HTTP error');
      const poses = await posRes.json();
      const rounds = await roundRes.json();
      const all = await infoRes.json();
      const pos = poses.find(p => p.code === this.context.pos);
      const round = rounds.find(r => r.code === this.context.round);
      this.heading = (pos ? `${pos.name} – ${pos.volume}. ročník` : this.context.pos) +
        (round ? `, ${round.name}` : `, ${this.context.round}`);
      this.rows = all.filter(r => r.round_code === this.context.round);
    } catch (e) {
      this.error = String(e);
    } finally {
      this.loading = false;
    }
  },
}));

// Documents round page: /documents/:pos/:round — category is per file
// (parsed from the filename or chosen manually in the select box).
// Submit groups entries by category and POSTs once per category to the
// existing /api/document/:pos/:round/:category/submit endpoint.
Alpine.data('documents_round', () => ({
  context: { pos: '', round: '' },
  posInfo: null,
  roundCodes: [],
  partCodes: [],
  typeCodes: [],
  categoryDocs: [],          // [{pos_code, category_code, category_code_document}]
  submitted: [],             // document rows tagged with category_code
  entries: [],
  message: '',
  uidSeq: 0,
  filenameRx: null,

  async init() {
    const parts = window.location.pathname.split('/').filter(Boolean).map(decodeURIComponent);
    // parts = ['documents', pos, round]
    if (parts.length !== 3 || parts[0] !== 'documents') {
      this.message = 'Neplatná adresa';
      return;
    }
    [, this.context.pos, this.context.round] = parts;

    const [posR, roundR, partR, typeR, catR] = await Promise.all([
      fetch('/api/enum/pos'),
      fetch('/api/enum/round'),
      fetch('/api/enum/competition-document-part'),
      fetch('/api/enum/competition-document-type'),
      fetch('/api/enum/pos-category'),
    ]);
    const poses = await posR.json();
    this.roundCodes = await roundR.json();
    this.partCodes = await partR.json();
    this.typeCodes = await typeR.json();
    const allCats = await catR.json();
    this.posInfo = poses.find(p => p.code === this.context.pos) || null;
    this.categoryDocs = allCats.filter(c => c.pos_code === this.context.pos);

    this.filenameRx = pure.buildFilenameRx(poses, this.roundCodes, this.partCodes, this.typeCodes, this.categoryDocs);

    // submitted documents, fetched per category and tagged with category_code
    const subs = await Promise.all(this.categoryDocs.map(c =>
      fetch(`/api/document/${this.context.pos}/${this.context.round}/${c.category_code}`)
        .then(r => (r.ok ? r.json() : []))
        .then(rows => rows.map(row => ({ ...row, category_code: c.category_code })))
    ));
    this.submitted = subs.flat();
  },

  get yy() { return pure.yyOf(); },

  get ctxInfo() {
    const p = this.posInfo;
    return 'súťaž: ' + (p ? p.name : this.context.pos) +
      ', skratka: ' + (p ? p.abbrev : '?') +
      ', ročník: ' + (p ? p.volume : '?') +
      ', kolo: ' + this.context.round +
      ', šk. rok: 20' + this.yy;
  },

  get submittedGroups() { return pure.submittedGroups(this.submitted); },

  /* ---------- filename parsing ---------- */
  parseFilename(name) { return pure.parseFilename(this.filenameRx, name); },

  // map the parsed category_code_document back to category_code
  categoryOfParsed(p) { return pure.categoryOfParsed(this.categoryDocs, p); },

  docCodeOf(categoryCode) { return pure.docCodeOf(this.categoryDocs, categoryCode); },

  extOf(name) { return pure.extOf(name); },

  /* ---------- acquisition ---------- */
  addFiles(ev) {
    const skipped = [];
    for (const file of ev.target.files) {
      const idKey = file.name + '|' + file.size + '|' + file.lastModified;
      if (this.entries.some(e => e.idKey === idKey)) { skipped.push(file.name); continue; }
      const p = this.parseFilename(file.name);
      this.entries.push({
        uid: ++this.uidSeq,
        idKey,
        file,
        name: file.name,
        parsed: p,
        attrs: {
          category: this.categoryOfParsed(p),
          part: p ? p.part : '',
          type: p ? p.type : '',
          is_hungarian: p ? p.is_hungarian : false,
          ext: p ? p.ext : this.extOf(file.name),
        },
      });
    }
    this.message = skipped.length ? 'Preskočené (už pridané): ' + skipped.join(', ') : '';
    ev.target.value = '';
  },

  remove(uid) { this.entries = this.entries.filter(e => e.uid !== uid); },
  clearAll() { this.entries = []; this.message = ''; },

  /* ---------- validation ---------- */
  keyOf(e) { return pure.entryKey(e.attrs, true); },

  existingKeys() { return pure.existingKeys(this.submitted, true); },

  duplicateKeys() { return pure.duplicateKeys(this.entries, true); },

  validate(e) {
    return pure.validateEntry(
      {
        posInfo: this.posInfo,
        round: this.context.round,
        yy: this.yy,
        expectedDocCode: (attrs, parsed) => {
          const sel = this.categoryDocs.find(c => c.category_code === attrs.category);
          return sel ? (sel.category_code_document || '') : parsed.category_code_document;
        },
      },
      e, this.entries, this.submitted, true
    );
  },

  statusOf(e) {
    const v = this.validate(e);
    return v.errors.concat(v.warnings);
  },

  get canSubmit() {
    return this.entries.length > 0 && !this.entries.some(e => this.validate(e).errors.length > 0);
  },

  /* ---------- generated document name ---------- */
  nameFromAttrs(attrs) {
    return pure.nameFromAttrs(
      { posInfo: this.posInfo, round: this.context.round, yy: this.yy, categoryDocs: this.categoryDocs },
      attrs, true
    );
  },

  generatedName(e) { return this.nameFromAttrs(e.attrs); },
  docName(s) {
    return this.nameFromAttrs({
      category: s.category_code,
      part: s.document_part, type: s.document_type,
      is_hungarian: !!s.is_hungarian, ext: s.document_ext,
    });
  },

  partName(code) {
    const p = this.partCodes.find(x => x.code === code);
    return p ? p.name : code;
  },
  typeName(code) {
    const t = this.typeCodes.find(x => x.code === code);
    return t ? t.name : code;
  },

  /* ---------- submission: one POST per category ---------- */
  async submitAll() {
    const groups = new Map();
    for (const e of this.entries) {
      if (!groups.has(e.attrs.category)) groups.set(e.attrs.category, []);
      groups.get(e.attrs.category).push(e);
    }
    for (const [cat, list] of groups) {
      const fd = new FormData();
      list.forEach(e => fd.append('files', e.file, e.name));
      fd.append('metadata', JSON.stringify(list.map((e, i) => ({
        file_index: i,
        document_part: e.attrs.part || null,
        document_type: e.attrs.type,
        document_ext: e.attrs.ext,
        is_hungarian: e.attrs.is_hungarian,
      }))));
      const res = await fetch(
        `/api/document/${this.context.pos}/${this.context.round}/${cat}/submit`,
        { method: 'POST', body: fd }
      );
      if (!res.ok) {
        this.message = 'Chyba pri odosielaní (kategória ' + cat + '): ' + res.status + ' ' + (await res.text());
        return;
      }
    }
    window.location.reload();
  },

  async deleteDoc(s) {
    const res = await fetch(
      `/api/document/${this.context.pos}/${this.context.round}/${s.category_code}`,
      {
        method: 'DELETE',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          document_part: s.document_part,
          document_type: s.document_type,
          document_ext: s.document_ext,
          is_hungarian: !!s.is_hungarian,
        }),
      }
    );
    if (res.ok) {
      this.submitted = this.submitted.filter(x =>
        !(x.category_code === s.category_code &&
          x.document_part === s.document_part && x.document_type === s.document_type &&
          x.document_ext === s.document_ext && !!x.is_hungarian === !!s.is_hungarian));
      this.message = 'Vymazané: ' + this.docName(s);
    } else {
      this.message = 'Chyba pri mazaní: ' + res.status + ' ' + (await res.text());
    }
  },
}));

// Timeline: /timeline — bucketing done client-side, strictly by starts_on.
Alpine.data('timeline', () => ({
  entries: [],
  loading: true,
  error: '',

  async init() {
    try {
      const res = await fetch('/api/timeline');
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      this.entries = await res.json();
    } catch (e) {
      this.error = String(e);
    } finally {
      this.loading = false;
    }
  },

  // Flat list: {type:'sec'} header item followed by its {type:'row'} items.
  // One x-for over a single-root <tr> per item — x-for templates with multiple
  // roots are ignored by Alpine ("x-for templates require a single root element").
  get view() { return pure.bucketView(this.entries); },

  fmtD(iso) { return pure.fmtD(iso); },

  // same rules as the terminovnik cell_text: "do X", "do X/Y", "X–Y", "X"
  dateText(e) { return pure.dateText(e); },

  statusOf(e) { return pure.statusText(e); },

  href(e) {
    return `/podklady/${e.pos_code}/${e.round_code}/${e.category_code}`;
  },
}));

Alpine.start();
