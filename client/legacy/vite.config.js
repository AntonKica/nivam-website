import { defineConfig } from 'vite';
import { resolve } from 'path';

// Legacy Alpine.js app (transitional; removed once the Angular app in ../src
// is complete). Vite root is this directory so dev URLs and the dist output
// layout are unchanged: pages build to client/dist/*.html (nginx web root).
//
// Serve podklady_round.html for /podklady/:pos/:round and
// documents_round.html for /documents/:pos/:round (exactly 2 segments),
// podklady.html for /podklady/:pos/:round/:cat,
// documents.html for /documents/:pos/:round/:cat and
// terminovnik.html for / (SPA-style fallback alongside the API proxy).
const spaFallback = {
  name: 'spa-fallback',
  configureServer(server) {
    server.middlewares.use((req, res, next) => {
      if (req.url && /^\/podklady\/[^/]+\/[^/?]+$/.test(req.url)) {
        req.url = '/podklady_round.html';
      } else if (req.url && /^\/podklady\/[^/]+\/[^/]+\/[^/?]+/.test(req.url)) {
        req.url = '/podklady.html';
      } else if (req.url && /^\/documents\/[^/]+\/[^/?]+$/.test(req.url)) {
        req.url = '/documents_round.html';
      } else if (req.url && /^\/documents\/[^/]+\/[^/]+\/[^/?]+/.test(req.url)) {
        req.url = '/documents.html';
      } else if (req.url === '/' || req.url === '/terminovnik') {
        req.url = '/terminovnik.html';
      } else if (req.url === '/timeline') {
        req.url = '/timeline.html';
      }
      next();
    });
  },
  configurePreviewServer(server) {
    server.middlewares.use((req, res, next) => {
      if (req.url && /^\/podklady\/[^/]+\/[^/?]+$/.test(req.url)) {
        req.url = '/podklady_round.html';
      } else if (req.url && /^\/podklady\/[^/]+\/[^/?]+/.test(req.url)) {
        req.url = '/podklady.html';
      } else if (req.url && /^\/documents\/[^/]+\/[^/?]+$/.test(req.url)) {
        req.url = '/documents_round.html';
      } else if (req.url && /^\/documents\/[^/]+\/[^/]+\/[^/?]+/.test(req.url)) {
        req.url = '/documents.html';
      } else if (req.url === '/' || req.url === '/terminovnik') {
        req.url = '/terminovnik.html';
      } else if (req.url === '/timeline') {
        req.url = '/timeline.html';
      }
      next();
    });
  },
};

export default defineConfig({
  root: __dirname,
  plugins: [spaFallback],
  server: {
    port: 5173,
    proxy: {
      '/api': 'http://127.0.0.1:3000',
    },
  },
  build: {
    outDir: '../dist',
    rollupOptions: {
      input: {
        terminovnik: resolve(__dirname, 'terminovnik.html'),
        podklady: resolve(__dirname, 'podklady.html'),
        podklady_round: resolve(__dirname, 'podklady_round.html'),
        documents: resolve(__dirname, 'documents.html'),
        documents_round: resolve(__dirname, 'documents_round.html'),
        timeline: resolve(__dirname, 'timeline.html'),
      },
    },
  },
});
