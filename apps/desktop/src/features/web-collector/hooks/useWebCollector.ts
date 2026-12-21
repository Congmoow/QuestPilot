import { useCallback, useEffect, useState } from 'react';
import { toast } from 'sonner';
import api, {
  type CreateQuestionInput,
  type PtaProblemSetSummary,
  type WebCollectorNavAction,
  type WebCollectorStatus,
} from '../../../api';
import { getBrowserDevMode } from '../../../lib/desktopRuntime';
import { normalizeCollectedQuestions } from '../utils/normalizeExtracted';

export const CHAOXING_HOME_URL = 'https://i.chaoxing.com';
export const PTA_HOME_URL = 'https://pintia.cn/problem-sets/dashboard';

export interface WebExtractSummary {
  url: string;
  title: string;
  detectedSite: string;
  strategy: string;
  addedCount: number;
  skippedCount: number;
  totalExtracted: number;
  uncertainCount: number;
  imageQuestionCount: number;
  localizedImageCount: number;
  failedImageCount: number;
  hasFontObfuscation: boolean;
  warnings: string[];
  crossOriginFrameUrls: string[];
  rawPageText: string;
}

interface UseWebCollectorOptions {
  hasApiKey: boolean;
  onApplyQuestions: (
    questions: CreateQuestionInput[],
    options: { append: boolean },
  ) => { addedCount: number; skippedCount: number };
  onParseRawTextWithAi: (rawText: string) => Promise<void>;
}

const INITIAL_STATUS: WebCollectorStatus = {
  open: false,
  url: null,
  title: null,
  loading: false,
  detectedSite: 'generic',
};

export function useWebCollector({
  hasApiKey,
  onApplyQuestions,
  onParseRawTextWithAi,
}: UseWebCollectorOptions) {
  const browserDevMode = getBrowserDevMode();
  const [status, setStatus] = useState<WebCollectorStatus>(INITIAL_STATUS);
  const [urlInput, setUrlInput] = useState(CHAOXING_HOME_URL);
  const [opening, setOpening] = useState(false);
  const [extracting, setExtracting] = useState(false);
  const [clearingSession, setClearingSession] = useState(false);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [lastExtract, setLastExtract] = useState<WebExtractSummary | null>(null);
  const [clearSessionConfirmOpen, setClearSessionConfirmOpen] = useState(false);
  const [ptaProblemSets, setPtaProblemSets] = useState<PtaProblemSetSummary[]>([]);
  const [loadingPtaSets, setLoadingPtaSets] = useState(false);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;

    void api.webCollector
      .subscribe((event) => {
        if (!active) return;
        if (event.kind === 'opened') {
          setStatus({
            open: true,
            url: event.url,
            title: event.title,
            loading: false,
            detectedSite: event.detectedSite,
          });
          if (event.url) setUrlInput(event.url);
        } else if (event.kind === 'navigated') {
          setStatus({
            open: true,
            url: event.url,
            title: event.title,
            loading: event.loading,
            detectedSite: event.detectedSite,
          });
          if (event.url) setUrlInput(event.url);
        } else if (event.kind === 'closed') {
          setStatus(INITIAL_STATUS);
        }
      })
      .then((fn) => {
        if (!active) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {
        // 测试/非事件环境中静默跳过
      });

    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const openCollector = useCallback(async (targetUrl?: string) => {
    const cleanUrl = (targetUrl ?? CHAOXING_HOME_URL).trim() || CHAOXING_HOME_URL;
    setOpening(true);
    setErrorMessage(null);
    try {
      const next = await api.webCollector.open(cleanUrl);
      setStatus(next);
      if (next.url) setUrlInput(next.url);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err || '打开网页采集窗口失败');
      setErrorMessage(msg);
      toast.error(msg);
    } finally {
      setOpening(false);
    }
  }, []);

  const openChaoxing = useCallback(() => openCollector(CHAOXING_HOME_URL), [openCollector]);
  const openPta = useCallback(() => openCollector(PTA_HOME_URL), [openCollector]);

  const loadPtaProblemSets = useCallback(async () => {
    setLoadingPtaSets(true);
    setErrorMessage(null);
    try {
      const list = await api.webCollector.listPtaProblemSets();
      setPtaProblemSets(list);
      if (list.length === 0) {
        toast.warning('未获取到 PTA 题集，请先确认已在采集窗口登录 PTA');
      } else {
        toast.success(`已读取 ${list.length} 个 PTA 题集，选择后可直达采集`);
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err || '加载 PTA 题集列表失败');
      setErrorMessage(msg);
      toast.error(msg);
    } finally {
      setLoadingPtaSets(false);
    }
  }, []);

  const navigateToUrl = useCallback(async (targetUrl: string) => {
    const cleanUrl = targetUrl.trim();
    if (!cleanUrl) return;
    setOpening(true);
    setErrorMessage(null);
    try {
      const next = await api.webCollector.navigate(cleanUrl);
      setStatus(next);
      if (next.url) setUrlInput(next.url);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err || '网页跳转失败');
      setErrorMessage(msg);
      toast.error(msg);
    } finally {
      setOpening(false);
    }
  }, []);

  const runNavAction = useCallback(async (action: WebCollectorNavAction) => {
    setErrorMessage(null);
    try {
      const next = await api.webCollector.navAction(action);
      setStatus(next);
      if (next.url) setUrlInput(next.url);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err || '操作采集窗口失败');
      setErrorMessage(msg);
      toast.error(msg);
    }
  }, []);

  const extractCurrentPage = useCallback(
    async ({ append }: { append: boolean }) => {
      setExtracting(true);
      setErrorMessage(null);
      try {
        const payload = await api.webCollector.extract();
        const normalized = normalizeCollectedQuestions(payload.questions);

        let addedCount = 0;
        let skippedCount = 0;
        if (normalized.questions.length > 0) {
          const applied = onApplyQuestions(normalized.questions, { append });
          addedCount = applied.addedCount;
          skippedCount = applied.skippedCount;
        }

        const summary: WebExtractSummary = {
          url: payload.url,
          title: payload.title,
          detectedSite: payload.detectedSite,
          strategy: payload.strategy,
          addedCount,
          skippedCount,
          totalExtracted: normalized.questions.length,
          uncertainCount: normalized.uncertainCount,
          imageQuestionCount: normalized.imageQuestionCount,
          localizedImageCount: payload.localizedImageCount,
          failedImageCount: payload.failedImageCount,
          hasFontObfuscation: payload.hasFontObfuscation,
          warnings: payload.warnings,
          crossOriginFrameUrls: payload.crossOriginFrameUrls,
          rawPageText: payload.rawPageText,
        };
        setLastExtract(summary);

        if (normalized.questions.length > 0) {
          const dupPart = skippedCount > 0 ? `，自动跳过 ${skippedCount} 道重复题` : '';
          const imgPart =
            payload.localizedImageCount > 0
              ? `，已保存 ${payload.localizedImageCount} 张本地图片`
              : '';
          toast.success(
            `${append ? '追加采集完成' : '采集完成'}：新增 ${addedCount} 题${dupPart}${imgPart}`,
          );
        } else if (payload.crossOriginFrameUrls.length > 0) {
          toast.info('检测到内嵌跨域作业页，请点击下方「直达内嵌作业页」后再采集');
        } else if (payload.rawPageText.trim().length > 0) {
          toast.info('当前页未匹配到学习通固定结构，可点击「用 AI 解析当前页文本」智能提取');
        } else {
          toast.warning('当前页未检测到可提取的题目，请确认已进入已批阅作业或测验详情页');
        }
      } catch (err) {
        const msg = err instanceof Error ? err.message : String(err || '提取当前页题目失败');
        setErrorMessage(msg);
        toast.error(msg);
      } finally {
        setExtracting(false);
      }
    },
    [onApplyQuestions],
  );

  const parseCurrentPageWithAi = useCallback(async () => {
    if (!hasApiKey) {
      toast.warning('请先在系统设置中配置 API Key 后再使用 AI 兜底解析');
      return;
    }
    setExtracting(true);
    setErrorMessage(null);
    try {
      const payload = await api.webCollector.extract();
      const rawText = payload.rawPageText.trim();
      setLastExtract({
        url: payload.url,
        title: payload.title,
        detectedSite: payload.detectedSite,
        strategy: 'ai_fallback',
        addedCount: 0,
        skippedCount: 0,
        totalExtracted: 0,
        uncertainCount: 0,
        imageQuestionCount: 0,
        localizedImageCount: payload.localizedImageCount,
        failedImageCount: payload.failedImageCount,
        hasFontObfuscation: payload.hasFontObfuscation,
        warnings: payload.warnings,
        crossOriginFrameUrls: payload.crossOriginFrameUrls,
        rawPageText: rawText,
      });
      if (!rawText) {
        toast.warning('当前网页正文为空，请确认页面已加载完成后再试');
        return;
      }
      await onParseRawTextWithAi(rawText);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err || '提取当前页正文失败');
      setErrorMessage(msg);
      toast.error(msg);
    } finally {
      setExtracting(false);
    }
  }, [hasApiKey, onParseRawTextWithAi]);

  const clearSession = useCallback(async () => {
    setClearingSession(true);
    setErrorMessage(null);
    try {
      await api.webCollector.clearSession();
      setPtaProblemSets([]);
      setClearSessionConfirmOpen(false);
      toast.success('已清除网页采集窗口登录态，下次需要重新登录');
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err || '清除登录态失败');
      setErrorMessage(msg);
      toast.error(msg);
    } finally {
      setClearingSession(false);
    }
  }, []);

  const closeCollector = useCallback(async () => {
    try {
      await api.webCollector.close();
      setStatus(INITIAL_STATUS);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err || '关闭采集窗口失败');
      toast.error(msg);
    }
  }, []);

  return {
    browserDevMode,
    status,
    urlInput,
    setUrlInput,
    opening,
    extracting,
    clearingSession,
    errorMessage,
    lastExtract,
    clearSessionConfirmOpen,
    setClearSessionConfirmOpen,
    ptaProblemSets,
    loadingPtaSets,
    openCollector,
    openChaoxing,
    openPta,
    loadPtaProblemSets,
    navigateToUrl,
    runNavAction,
    extractCurrentPage,
    parseCurrentPageWithAi,
    clearSession,
    closeCollector,
  };
}
