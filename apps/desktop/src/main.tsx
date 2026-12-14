import React from 'react';
import ReactDOM from 'react-dom/client';
import { QueryClientProvider } from '@tanstack/react-query';
import App from './App';
import { queryClient } from './lib/queryClient';
import './index.css';

async function bootstrap() {
  // 仅在开发服务器且无 Tauri 宿主时按需加载浏览器开发桥接；生产构建会被静态裁剪（0 字节）
  if (import.meta.env.DEV && typeof window !== 'undefined' && !('__TAURI_INTERNALS__' in window)) {
    const { probeDevHttpBridge, installBrowserHttpBridge } =
      await import('./lib/browserHttpBridge');
    const bridgeHealth = await probeDevHttpBridge();
    if (bridgeHealth) {
      installBrowserHttpBridge(bridgeHealth);
    } else {
      const { installBrowserDevRuntime } = await import('./lib/browserDevRuntime');
      installBrowserDevRuntime();
    }
  }

  ReactDOM.createRoot(document.getElementById('root')!).render(
    <React.StrictMode>
      <QueryClientProvider client={queryClient}>
        <App />
      </QueryClientProvider>
    </React.StrictMode>,
  );
}

void bootstrap();
