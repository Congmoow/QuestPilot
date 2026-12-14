import path from 'node:path';
import babel from '@rolldown/plugin-babel';
import tailwindcss from '@tailwindcss/vite';
import react, { reactCompilerPreset } from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [
    tailwindcss(),
    react(),
    babel({
      presets: [reactCompilerPreset()],
    }),
  ],
  resolve: {
    alias: {
      '@': path.resolve(import.meta.dirname, './src'),
    },
  },
  base: './',
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    assetsInlineLimit: 4096,
    sourcemap: false,
    chunkSizeWarningLimit: 1000,
  },
  server: {
    host: '127.0.0.1',
    port: 5173,
    strictPort: true,
    proxy: {
      // 开发态自动转发至本地 Rust axum HTTP 桥，避免跨域并支持 SSE 实时变更流与流式 AI 代理
      '/__qp_dev_bridge': {
        target: process.env.QP_DEV_BRIDGE_URL || 'http://127.0.0.1:38422',
        changeOrigin: false,
        rewrite: (reqPath) => reqPath.replace(/^\/__qp_dev_bridge/, ''),
      },
    },
  },
});
