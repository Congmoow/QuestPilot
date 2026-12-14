import { spawn } from 'node:child_process';
import process from 'node:process';

const bridgePort = process.env.QP_DEV_BRIDGE_PORT || '38422';
const bridgeUrl = `http://127.0.0.1:${bridgePort}`;
const fullMode = process.argv.includes('--full');
const dbArgIndex = process.argv.indexOf('--db');
const customDb = dbArgIndex >= 0 ? process.argv[dbArgIndex + 1] : process.env.QP_DEV_BRIDGE_DB;

const cargoArgs = fullMode
  ? ['run', '-p', 'questpilot-tauri', '--features', 'dev-bridge', '--bin', 'questpilot-dev-bridge']
  : [
      'run',
      '-p',
      'questpilot-tauri',
      '--no-default-features',
      '--features',
      'dev-bridge',
      '--bin',
      'questpilot-dev-bridge',
    ];

cargoArgs.push('--', '--port', bridgePort);
if (customDb) {
  cargoArgs.push('--db', customDb);
}

console.log(
  `[dev:bridge] 正在启动 Rust 本地 HTTP 桥 (${fullMode ? 'full' : 'dev-lite'}) -> ${bridgeUrl}`,
);

const bridgeChild = spawn('cargo', cargoArgs, {
  stdio: 'inherit',
  shell: false,
  env: { ...process.env },
});

let viteChild = null;
let shuttingDown = false;

const shutdown = (code = 0) => {
  if (shuttingDown) return;
  shuttingDown = true;
  if (viteChild && !viteChild.killed) viteChild.kill();
  if (bridgeChild && !bridgeChild.killed) bridgeChild.kill();
  process.exit(code);
};

process.on('SIGINT', () => shutdown(0));
process.on('SIGTERM', () => shutdown(0));

bridgeChild.on('exit', (code) => {
  if (!shuttingDown) {
    console.error(`[dev:bridge] Rust HTTP 桥进程退出（code=${code ?? 'null'}）`);
    shutdown(code ?? 1);
  }
});

async function waitForBridgeHealth(timeoutMs = 180_000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (shuttingDown) return false;
    try {
      const res = await fetch(`${bridgeUrl}/health`);
      if (res.ok) {
        const payload = await res.json();
        console.log(`[dev:bridge] HTTP 桥已就绪，SQLite: ${payload.dbPath}`);
        return true;
      }
    } catch {
      // 等待编译和端口绑定
    }
    await new Promise((resolve) => setTimeout(resolve, 600));
  }
  return false;
}

const ready = await waitForBridgeHealth();
if (!ready) {
  console.error('[dev:bridge] 等待 Rust HTTP 桥就绪超时');
  shutdown(1);
}

const pnpmBin = process.platform === 'win32' ? 'pnpm.cmd' : 'pnpm';
viteChild = spawn(pnpmBin, ['run', 'dev'], {
  stdio: 'inherit',
  shell: process.platform === 'win32',
  env: {
    ...process.env,
    QP_DEV_BRIDGE_URL: bridgeUrl,
  },
});

viteChild.on('exit', (code) => {
  if (!shuttingDown) {
    shutdown(code ?? 0);
  }
});
