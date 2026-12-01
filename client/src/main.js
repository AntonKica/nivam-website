import Alpine from 'alpinejs';
import 'htmx.org';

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
          title: `${pos.name} – ${pos.volume}. ročník`,
          cells: [],
        });
        for (const c of g.categories) {
          const byRound = Object.fromEntries(c.cells.map(cell => [cell.round_code, cell]));
          const cells = this.rounds.map(r => byRound[r.code] || {
            round_code: r.code, text: '', href: '', done: false,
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
}));

// Detail page: /podklady/:pos/:round/:category
Alpine.data('podklady', () => ({
  data: null,
  loading: true,
  error: '',
  async init() {
    const parts = window.location.pathname.split('/').filter(Boolean);
    // parts = ['podklady', pos, round, category]
    if (parts.length !== 4 || parts[0] !== 'podklady') {
      this.error = 'Neplatná adresa';
      this.loading = false;
      return;
    }
    const [, pos, round, cat] = parts;
    try {
      const res = await fetch(`/api/podklady/${pos}/${round}/${cat}`);
      if (res.status === 404) throw new Error('Neexistuje');
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      this.data = await res.json();
    } catch (e) {
      this.error = String(e);
    } finally {
      this.loading = false;
    }
  },
}));

Alpine.start();
