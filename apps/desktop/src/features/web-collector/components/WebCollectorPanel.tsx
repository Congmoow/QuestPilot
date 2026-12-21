import type { FormEvent } from 'react';
import {
  ArrowLeft,
  ArrowRight,
  Download,
  ExternalLink,
  Globe,
  Image as ImageIcon,
  List,
  LogOut,
  Plus,
  RefreshCw,
  Square,
  Wand2,
  X,
} from 'lucide-react';
import ConfirmDialog from '../../../components/ConfirmDialog';
import {
  ActionButton,
  AlertBanner,
  SelectInput,
  SurfaceCard,
  TextInput,
} from '../../../components/ui';
import type { PtaProblemSetSummary, WebCollectorNavAction, WebCollectorStatus } from '../../../api';
import type { WebExtractSummary } from '../hooks/useWebCollector';

interface WebCollectorPanelProps {
  browserDevMode: 'mock' | 'http-bridge' | null;
  status: WebCollectorStatus;
  urlInput: string;
  onUrlInputChange: (val: string) => void;
  opening: boolean;
  extracting: boolean;
  parsingAi: boolean;
  importing: boolean;
  clearingSession: boolean;
  hasApiKey: boolean;
  existingDraftCount: number;
  errorMessage: string | null;
  lastExtract: WebExtractSummary | null;
  clearSessionConfirmOpen: boolean;
  onClearSessionConfirmChange: (open: boolean) => void;
  ptaProblemSets: PtaProblemSetSummary[];
  loadingPtaSets: boolean;
  onOpenChaoxing: () => void;
  onOpenPta: () => void;
  onLoadPtaProblemSets: () => void;
  onOpenCustomUrl: (url: string) => void;
  onNavigateToUrl: (url: string) => void;
  onNavAction: (action: WebCollectorNavAction) => void;
  onExtractCurrent: (append: boolean) => void;
  onParseWithAi: () => void;
  onStopAiParsing: () => void;
  onClearSession: () => void;
  onCloseCollector: () => void;
}

const STRATEGY_LABELS: Record<string, string> = {
  chaoxing_v2: '学习通新版规则',
  chaoxing_v1: '学习通旧版规则',
  pta_api: 'PTA 题集接口提取',
  generic_text: '通用正文提取',
  ai_fallback: 'AI 智能兜底',
};

export const WebCollectorPanel = ({
  browserDevMode,
  status,
  urlInput,
  onUrlInputChange,
  opening,
  extracting,
  parsingAi,
  importing,
  clearingSession,
  hasApiKey,
  existingDraftCount,
  errorMessage,
  lastExtract,
  clearSessionConfirmOpen,
  onClearSessionConfirmChange,
  ptaProblemSets,
  loadingPtaSets,
  onOpenChaoxing,
  onOpenPta,
  onLoadPtaProblemSets,
  onOpenCustomUrl,
  onNavigateToUrl,
  onNavAction,
  onExtractCurrent,
  onParseWithAi,
  onStopAiParsing,
  onClearSession,
  onCloseCollector,
}: WebCollectorPanelProps) => {
  const busy = opening || extracting || parsingAi || importing || loadingPtaSets;

  const handleUrlSubmit = (e: FormEvent) => {
    e.preventDefault();
    if (!urlInput.trim()) return;
    if (status.open) {
      onNavigateToUrl(urlInput);
    } else {
      onOpenCustomUrl(urlInput);
    }
  };

  return (
    <div className="flex flex-col gap-4">
      <SurfaceCard className="flex flex-col gap-5" padding="p-5">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <div className="flex items-center gap-2">
              <h2 className="text-base font-bold text-gray-900 dark:text-white">
                学习通 / PTA 网页采集导入
              </h2>
              {status.open && (
                <span className="inline-flex items-center gap-1.5 rounded-full border border-emerald-200 bg-emerald-50 px-2.5 py-0.5 text-xs font-medium text-emerald-700 dark:border-emerald-900/70 dark:bg-emerald-950/50 dark:text-emerald-300">
                  <span className="size-1.5 rounded-full bg-emerald-500" />
                  {status.detectedSite === 'chaoxing'
                    ? '已连接学习通'
                    : status.detectedSite === 'pta'
                      ? '已连接 PTA'
                      : '采集窗已打开'}
                </span>
              )}
              {browserDevMode === 'mock' && (
                <span className="rounded-full border border-gray-200 bg-gray-100 px-2 py-0.5 text-[11px] font-medium text-gray-600 dark:border-gray-700 dark:bg-gray-800 dark:text-gray-300">
                  浏览器模拟预览
                </span>
              )}
            </div>
            <p className="mt-1 text-xs leading-5 text-gray-500 dark:text-gray-400">
              在独立隔离窗口中自行登录学习通或
              PTA（拼题A），打开作业/题集页即可一键采集题目与配图（独立保存登录态，无需每次登录）。
            </p>
          </div>
          {status.open && (
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                onClick={() => onNavAction('focus')}
                disabled={busy}
                className="inline-flex items-center gap-1 rounded-lg border border-gray-200 px-2.5 py-1.5 text-xs font-medium text-gray-700 transition-colors hover:bg-gray-100 disabled:opacity-50 dark:border-gray-700 dark:text-gray-200 dark:hover:bg-gray-800"
                title="将采集窗口置于最前"
              >
                <ExternalLink size={13} />
                置顶窗口
              </button>
              <button
                type="button"
                onClick={onCloseCollector}
                disabled={busy}
                aria-label="关闭采集窗口"
                title="关闭采集窗口"
                className="inline-flex size-8 items-center justify-center rounded-lg border border-gray-200 text-gray-500 transition-colors hover:bg-gray-100 hover:text-gray-900 disabled:opacity-50 dark:border-gray-700 dark:text-gray-400 dark:hover:bg-gray-800 dark:hover:text-gray-100"
              >
                <X size={14} />
              </button>
            </div>
          )}
        </div>

        {browserDevMode === 'http-bridge' && (
          <AlertBanner type="info" title="当前处于浏览器 HTTP 桥接调试模式">
            独立学习通采集窗口依赖 Tauri 原生 WebView2，请在桌面端运行（开发态可直接运行{' '}
            <code className="font-mono">pnpm run tauri:dev:lite</code>
            ）。本地题目图片存储与渲染在当前模式仍可正常调试。
          </AlertBanner>
        )}

        {!status.open ? (
          <div className="space-y-4">
            <div className="grid gap-2.5 rounded-xl border border-gray-200/80 bg-gray-50/70 p-4 text-xs text-gray-600 sm:grid-cols-3 dark:border-gray-800 dark:bg-[#141414] dark:text-gray-300">
              <div className="space-y-1">
                <p className="font-semibold text-gray-900 dark:text-gray-100">1. 打开并登录</p>
                <p className="leading-5 text-gray-500 dark:text-gray-400">
                  打开学习通或 PTA（拼题A）官方页登录，独立目录自动保存登录态。
                </p>
              </div>
              <div className="space-y-1">
                <p className="font-semibold text-gray-900 dark:text-gray-100">2. 进入作业 / 题集</p>
                <p className="leading-5 text-gray-500 dark:text-gray-400">
                  学习通打开已批阅作业，PTA 打开任意有权限的题目集（支持列表直达）。
                </p>
              </div>
              <div className="space-y-1">
                <p className="font-semibold text-gray-900 dark:text-gray-100">3. 一键采集与追加</p>
                <p className="leading-5 text-gray-500 dark:text-gray-400">
                  提取文字与配图到右侧预览区，多份作业/题集可连续追加自动去重。
                </p>
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-3">
              <ActionButton
                icon={Globe}
                onClick={onOpenChaoxing}
                loading={opening}
                disabled={busy}
                data-testid="web-collector-open-chaoxing"
                className="min-w-40"
              >
                打开学习通
              </ActionButton>
              <ActionButton
                variant="secondary"
                icon={Globe}
                onClick={onOpenPta}
                loading={opening}
                disabled={busy}
                data-testid="web-collector-open-pta"
                className="min-w-40"
              >
                打开 PTA（拼题A）
              </ActionButton>
              <ActionButton
                variant="secondary"
                icon={LogOut}
                onClick={() => onClearSessionConfirmChange(true)}
                disabled={busy || clearingSession}
              >
                清除登录态
              </ActionButton>
            </div>

            <form onSubmit={handleUrlSubmit} className="flex items-center gap-2 pt-1">
              <TextInput
                value={urlInput}
                onChange={(e) => onUrlInputChange(e.target.value)}
                placeholder="或输入自定义作业网页地址（https://...）"
                aria-label="自定义采集网页地址"
                className="flex-1"
              />
              <ActionButton type="submit" variant="secondary" disabled={busy || !urlInput.trim()}>
                打开网址
              </ActionButton>
            </form>
          </div>
        ) : (
          <div className="space-y-4">
            <form onSubmit={handleUrlSubmit} className="flex flex-wrap items-center gap-2">
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  onClick={() => onNavAction('back')}
                  disabled={busy}
                  aria-label="后退"
                  title="后退"
                  className="inline-flex size-9 items-center justify-center rounded-lg border border-gray-200 text-gray-600 transition-colors hover:bg-gray-100 disabled:opacity-40 dark:border-gray-700 dark:text-gray-300 dark:hover:bg-gray-800"
                >
                  <ArrowLeft size={15} />
                </button>
                <button
                  type="button"
                  onClick={() => onNavAction('forward')}
                  disabled={busy}
                  aria-label="前进"
                  title="前进"
                  className="inline-flex size-9 items-center justify-center rounded-lg border border-gray-200 text-gray-600 transition-colors hover:bg-gray-100 disabled:opacity-40 dark:border-gray-700 dark:text-gray-300 dark:hover:bg-gray-800"
                >
                  <ArrowRight size={15} />
                </button>
                <button
                  type="button"
                  onClick={() => onNavAction('reload')}
                  disabled={busy}
                  aria-label="刷新页面"
                  title="刷新页面"
                  className="inline-flex size-9 items-center justify-center rounded-lg border border-gray-200 text-gray-600 transition-colors hover:bg-gray-100 disabled:opacity-40 dark:border-gray-700 dark:text-gray-300 dark:hover:bg-gray-800"
                >
                  <RefreshCw size={14} className={status.loading ? 'animate-spin' : undefined} />
                </button>
              </div>
              <TextInput
                value={urlInput}
                onChange={(e) => onUrlInputChange(e.target.value)}
                placeholder="https://i.chaoxing.com"
                aria-label="当前采集窗口网址"
                className="min-w-[200px] flex-1 font-mono text-xs"
              />
              <ActionButton type="submit" size="sm" variant="secondary" disabled={busy}>
                前往
              </ActionButton>
            </form>

            {status.title && (
              <p className="truncate text-xs text-gray-500 dark:text-gray-400">
                当前页面：
                <span className="font-medium text-gray-700 dark:text-gray-200">{status.title}</span>
              </p>
            )}

            <div className="flex flex-wrap items-center gap-2">
              <ActionButton
                size="sm"
                variant={status.detectedSite === 'chaoxing' ? 'primary' : 'secondary'}
                onClick={onOpenChaoxing}
                disabled={busy}
              >
                学习通
              </ActionButton>
              <ActionButton
                size="sm"
                variant={status.detectedSite === 'pta' ? 'primary' : 'secondary'}
                onClick={onOpenPta}
                disabled={busy}
              >
                PTA（拼题A）
              </ActionButton>
              {status.detectedSite === 'pta' && (
                <ActionButton
                  size="sm"
                  variant="secondary"
                  icon={List}
                  onClick={onLoadPtaProblemSets}
                  loading={loadingPtaSets}
                  disabled={busy}
                  data-testid="web-collector-load-pta-sets"
                >
                  加载我的 PTA 题集
                </ActionButton>
              )}
            </div>

            {status.detectedSite === 'pta' && ptaProblemSets.length > 0 && (
              <SelectInput
                value=""
                onChange={(e) => {
                  const id = e.target.value;
                  if (id) {
                    onNavigateToUrl(`https://pintia.cn/problem-sets/${id}/exam/overview`);
                  }
                }}
                disabled={busy}
                aria-label="选择 PTA 题集跳转"
              >
                <option value="">选择 PTA 题集直达（共 {ptaProblemSets.length} 个）...</option>
                {ptaProblemSets.map((ps) => (
                  <option key={ps.id} value={ps.id}>
                    {ps.name}（{ps.id}）
                  </option>
                ))}
              </SelectInput>
            )}

            <div className="flex flex-wrap gap-2.5">
              {existingDraftCount > 0 ? (
                <>
                  <ActionButton
                    icon={Plus}
                    onClick={() => onExtractCurrent(true)}
                    loading={extracting}
                    disabled={busy}
                    data-testid="web-collector-append-btn"
                    className="min-w-44 flex-1"
                  >
                    {extracting ? '正在提取与保存图片...' : '追加采集当前页（自动去重）'}
                  </ActionButton>
                  <ActionButton
                    variant="secondary"
                    icon={Download}
                    onClick={() => onExtractCurrent(false)}
                    disabled={busy}
                    data-testid="web-collector-extract-btn"
                  >
                    覆盖重采
                  </ActionButton>
                </>
              ) : (
                <ActionButton
                  icon={Download}
                  onClick={() => onExtractCurrent(false)}
                  loading={extracting}
                  disabled={busy}
                  data-testid="web-collector-extract-btn"
                  className="min-w-48 flex-1"
                >
                  {extracting ? '正在提取与保存图片...' : '采集当前页题目'}
                </ActionButton>
              )}

              {parsingAi ? (
                <ActionButton
                  variant="secondary"
                  icon={Square}
                  onClick={onStopAiParsing}
                  data-testid="web-collector-stop-ai-btn"
                >
                  停止 AI 解析
                </ActionButton>
              ) : (
                <ActionButton
                  variant="secondary"
                  icon={Wand2}
                  onClick={onParseWithAi}
                  disabled={busy || !hasApiKey}
                  data-testid="web-collector-ai-fallback-btn"
                  title={
                    hasApiKey
                      ? '当学校页面结构特殊导致规则未提取到题目时，改用 AI 流式解析当前页正文'
                      : '请先在设置中配置 API Key'
                  }
                >
                  用 AI 解析当前页
                </ActionButton>
              )}
            </div>

            <div className="flex flex-wrap items-center justify-between gap-2 border-t border-gray-100 pt-3 text-xs text-gray-500 dark:border-gray-800 dark:text-gray-400">
              <span>仅用于个人学习复习归档，不保存学习通 / PTA 账号密码</span>
              <button
                type="button"
                onClick={() => onClearSessionConfirmChange(true)}
                disabled={busy || clearingSession}
                className="inline-flex items-center gap-1 font-medium text-gray-600 transition-colors hover:text-danger disabled:opacity-50 dark:text-gray-400 dark:hover:text-red-400"
              >
                <LogOut size={12} />
                清除登录态
              </button>
            </div>
          </div>
        )}
      </SurfaceCard>

      {lastExtract && (
        <SurfaceCard className="space-y-3" padding="p-4">
          <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
            <span className="font-semibold text-gray-800 dark:text-gray-100">
              最近采集：{lastExtract.title || '当前页'}
            </span>
            <div className="flex flex-wrap items-center gap-2 text-gray-500 dark:text-gray-400">
              <span>策略：{STRATEGY_LABELS[lastExtract.strategy] || lastExtract.strategy}</span>
              {lastExtract.totalExtracted > 0 && (
                <span>
                  新增 {lastExtract.addedCount} 题
                  {lastExtract.skippedCount > 0 ? ` · 去重 ${lastExtract.skippedCount} 题` : ''}
                </span>
              )}
              {lastExtract.localizedImageCount > 0 && (
                <span className="inline-flex items-center gap-1 text-emerald-600 dark:text-emerald-400">
                  <ImageIcon size={12} />
                  已保存 {lastExtract.localizedImageCount} 张图
                </span>
              )}
            </div>
          </div>

          {lastExtract.totalExtracted === 0 && lastExtract.crossOriginFrameUrls.length > 0 && (
            <AlertBanner type="info" title="检测到跨域内嵌作业页">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span>当前页题目位于跨域子框架内，可直接跳转至子框架地址后再采集：</span>
                <div className="flex flex-wrap gap-2">
                  {lastExtract.crossOriginFrameUrls.slice(0, 3).map((frameUrl, idx) => (
                    <ActionButton
                      key={frameUrl}
                      size="sm"
                      variant="secondary"
                      onClick={() => onNavigateToUrl(frameUrl)}
                      disabled={busy}
                    >
                      进入内嵌页 {lastExtract.crossOriginFrameUrls.length > 1 ? `#${idx + 1}` : ''}
                    </ActionButton>
                  ))}
                </div>
              </div>
            </AlertBanner>
          )}

          {lastExtract.warnings.length > 0 && (
            <AlertBanner
              type={lastExtract.hasFontObfuscation ? 'danger' : 'warning'}
              title={lastExtract.hasFontObfuscation ? '检测到加密字体风险' : '采集核对提示'}
            >
              <ul className="list-disc space-y-1 pl-4">
                {lastExtract.warnings.map((w, idx) => (
                  <li key={idx}>{w}</li>
                ))}
              </ul>
            </AlertBanner>
          )}
        </SurfaceCard>
      )}

      {errorMessage && (
        <AlertBanner type="danger" title="采集操作提示">
          <span className="whitespace-pre-line">{errorMessage}</span>
        </AlertBanner>
      )}

      <ConfirmDialog
        open={clearSessionConfirmOpen}
        title="清除网页采集登录态"
        message="将清空内置采集窗口的 Cookie 与本地缓存，下次打开学习通或 PTA 需要重新登录。不会影响 QuestPilot 中的题库和刷题记录。"
        confirmText="确认清除"
        type="danger"
        loading={clearingSession}
        onConfirm={() => void onClearSession()}
        onClose={() => onClearSessionConfirmChange(false)}
      />
    </div>
  );
};
