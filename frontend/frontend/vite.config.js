import { defineConfig } from 'vite';

// The Rust agent serves AG-UI on POST / (port 10000). The page calls /agent,
// which both the dev server and `vite preview` forward there.
const agentProxy = {
  '/agent': {
    target: process.env.AGENT_URL || 'http://localhost:10000',
    changeOrigin: true,
    rewrite: (path) => path.replace(/^\/agent/, '') || '/',
  },
};

export default defineConfig({
  root: './',
  build: {
    outDir: '../dist',
    emptyOutDir: true,
  },
  server: { proxy: agentProxy },
  // Cloud Run serves this under its own hostname.
  preview: { proxy: agentProxy, allowedHosts: true },
});
