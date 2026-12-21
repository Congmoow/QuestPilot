import type {
  AiGradeAnswerInput,
  AiGradeAnswerResult,
  ApiConfig,
  ChangeEvent,
  ChatHistory,
  ChatHistoryInput,
  CreatePromptInput,
  CreateQuestionBankInput,
  CreateQuestionInput,
  DailyActivityPoint,
  DashboardStats,
  DbChangedBatch,
  DedupResult,
  DueReviewItem,
  FsrsForecastDay,
  FsrsRating,
  FsrsReviewOutcome,
  ImportResult,
  KnowledgeMastery,
  KnowledgePoint,
  McpServerStatus,
  OperationLog,
  PaginatedQuestions,
  PaginatedWrongBookItems,
  PracticeRecord,
  PracticeRecordInput,
  PracticeStats,
  Prompt,
  PublicApiConfig,
  PublicApiProfile,
  Question,
  QuestionBank,
  QuestionRevision,
  ReviewState,
  SaveApiProfileInput,
  SemanticDedupResult,
  SemanticModelStatus,
  SimilarQuestion,
  TypesetExportOptions,
  TypesetPreview,
  Value as JsonValue,
  WrongBookCount,
  WrongBookItem,
  WrongBookPracticeResult,
} from '@questpilot/bindings';
import { registerMockQuestionMedia } from './questionMedia';

export const BROWSER_DEV_STORAGE_KEY = 'questpilot:browser-dev-runtime:v1';

const MOCK_TINY_PNG_DATA_URL =
  'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNgAAAAAgAB4iG8MwAAAABJRU5ErkJggg==';
const MOCK_CHAOXING_SAMPLE_IMG_FILENAME =
  'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.png';

function computeDeterministicHex64(input: string): string {
  let h1 = 0x811c9dc5;
  let h2 = 0x1000193;
  for (let i = 0; i < input.length; i += 1) {
    const code = input.charCodeAt(i);
    h1 = Math.imul(h1 ^ code, 0x01000193) >>> 0;
    h2 = Math.imul(h2 ^ (code + i), 0x85ebca6b) >>> 0;
  }
  const chunk = `${h1.toString(16).padStart(8, '0')}${h2.toString(16).padStart(8, '0')}`;
  return chunk.repeat(4).slice(0, 64);
}

interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

interface StoredQuestion extends Question {
  deletedAt: string | null;
}

interface StoredWrongEntry {
  questionId: number;
  bankId: number;
  wrongCount: number;
  correctCount: number;
  addedAt: string;
  lastWrongAt: string;
}

interface BrowserDevState {
  nextId: number;
  changeSeq: number;
  theme: 'light' | 'dark' | 'system';
  locale: 'zh-CN' | 'en-US';
  wrongBookThreshold: number;
  draft: JsonValue | null;
  apiConfig: PublicApiConfig;
  apiProfiles: PublicApiProfile[];
  banks: QuestionBank[];
  questions: StoredQuestion[];
  revisions: QuestionRevision[];
  practiceRecords: PracticeRecord[];
  wrongEntries: StoredWrongEntry[];
  reviewStates: Record<number, ReviewState>;
  knowledgePoints: KnowledgePoint[];
  questionKnowledgeMap: Record<number, number[]>;
  prompts: Prompt[];
  chatHistories: ChatHistory[];
  operationLogs: OperationLog[];
  activityHeatmap: DailyActivityPoint[];
  mcpStatus: McpServerStatus;
  semanticModel: SemanticModelStatus;
}

export interface BrowserDevController {
  active: true;
  mode: 'mock';
  reset: () => void;
  getState: () => BrowserDevState;
}

interface EventListenerEntry {
  eventId: number;
  event: string;
  callbackId: number;
}

const formatIsoDate = (daysOffset = 0): string => {
  const date = new Date(Date.now() + daysOffset * 86_400_000);
  return date.toISOString().slice(0, 10);
};

const formatDateTime = (daysOffset = 0): string => {
  const date = new Date(Date.now() + daysOffset * 86_400_000);
  return date.toISOString().replace('T', ' ').slice(0, 19);
};

const escapeHtml = (raw: string): string =>
  raw
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/\n/g, '<br/>');

const maskApiKey = (apiKey: string): string => {
  const trimmed = apiKey.trim();
  if (!trimmed) return '';
  if (trimmed.length <= 8) return `${trimmed.slice(0, 2)}****`;
  return `${trimmed.slice(0, 4)}...${trimmed.slice(-4)}`;
};

function createInitialState(): BrowserDevState {
  const now = formatDateTime(0);
  const yesterday = formatDateTime(-1);
  const twoDaysAgo = formatDateTime(-2);

  const banks: QuestionBank[] = [
    {
      id: 1,
      name: '计算机基础与算法示例库',
      description: '浏览器预览模式内置示例题库，包含单选、多选、判断、填空、简答与公式/代码题',
      createdAt: twoDaysAgo,
      updatedAt: now,
      questionCount: 6,
    },
    {
      id: 2,
      name: '高等数学与概率示例库',
      description: '包含 LaTeX 数学公式与解析的示例题库，可直接体验刷题、错题与排版预览',
      createdAt: yesterday,
      updatedAt: now,
      questionCount: 3,
    },
  ];

  const questions: StoredQuestion[] = [
    {
      id: 101,
      bankId: 1,
      type: 'single',
      content: '快速排序（QuickSort）在平均情况下的时间复杂度是多少？',
      options: [
        { id: 'A', text: '$O(n)$' },
        { id: 'B', text: '$O(n \\log n)$' },
        { id: 'C', text: '$O(n^2)$' },
        { id: 'D', text: '$O(\\log n)$' },
      ],
      answer: 'B',
      analysis:
        '每次划分期望将数组分为近似两半，递归树深度约 $\\log n$，每层比较开销 $O(n)$，因此平均复杂度为 $O(n \\log n)$。',
      createdAt: twoDaysAgo,
      updatedAt: twoDaysAgo,
      deletedAt: null,
    },
    {
      id: 102,
      bankId: 1,
      type: 'multiple',
      content: '以下哪些属于操作系统中死锁产生的四个必要条件？',
      options: [
        { id: 'A', text: '互斥条件（Mutual Exclusion）' },
        { id: 'B', text: '占有并等待（Hold and Wait）' },
        { id: 'C', text: '循环等待（Circular Wait）' },
        { id: 'D', text: '优先级反转（Priority Inversion）' },
      ],
      answer: 'ABC',
      analysis:
        '死锁四个必要条件为：互斥、占有并等待、不可剥夺（No Preemption）和循环等待；优先级反转不是必要条件。',
      createdAt: twoDaysAgo,
      updatedAt: twoDaysAgo,
      deletedAt: null,
    },
    {
      id: 103,
      bankId: 1,
      type: 'boolean',
      content:
        '在 SQLite 中开启 WAL（Write-Ahead Logging）模式后，读事务与写事务可以并发执行而不会互相阻塞。',
      options: null,
      answer: '正确',
      analysis:
        'WAL 将写操作追加写入独立的 `-wal` 文件，读操作可继续读取一致性快照，大幅提升桌面端并发读写性能。',
      createdAt: twoDaysAgo,
      updatedAt: yesterday,
      deletedAt: null,
    },
    {
      id: 104,
      bankId: 1,
      type: 'fill',
      content: 'TCP 建立可靠连接需要经过 ______ 次握手，断开连接通常需要 ______ 次挥手。',
      options: null,
      answer: '三|四',
      analysis:
        'TCP 通过三次握手同步双方初始序列号（ISN），通过四次挥手分别关闭两个方向的数据通道。',
      createdAt: yesterday,
      updatedAt: yesterday,
      deletedAt: null,
    },
    {
      id: 105,
      bankId: 1,
      type: 'short',
      content: '简述 B+ 树相比普通二叉树更适合作为数据库磁盘索引的核心原因。',
      options: null,
      answer:
        '高扇出降低树高以减少磁盘 I/O；叶子节点有序链表便于范围查询；内部节点不存完整记录可容纳更多索引键。',
      analysis: '可从磁盘页大小匹配、树高 $O(\\log_B N)$ 与范围扫描局部性三个角度作答。',
      createdAt: yesterday,
      updatedAt: yesterday,
      deletedAt: null,
    },
    {
      id: 106,
      bankId: 1,
      type: 'single',
      content:
        '下面这段 TypeScript 代码输出的结果是什么？\n```ts\nconst arr = [1, 2, 3].map((x) => x * 2);\nconsole.log(arr.reduce((a, b) => a + b, 0));\n```',
      options: [
        { id: 'A', text: '6' },
        { id: 'B', text: '12' },
        { id: 'C', text: '18' },
        { id: 'D', text: '24' },
      ],
      answer: 'B',
      analysis: '`map` 得到 `[2, 4, 6]`，`reduce` 求和得到 `12`。',
      createdAt: now,
      updatedAt: now,
      deletedAt: null,
    },
    {
      id: 201,
      bankId: 2,
      type: 'single',
      content: '极限 $\\lim_{x \\to 0} \\frac{\\sin x}{x}$ 的值为：',
      options: [
        { id: 'A', text: '0' },
        { id: 'B', text: '1' },
        { id: 'C', text: '$\\infty$' },
        { id: 'D', text: '不存在' },
      ],
      answer: 'B',
      analysis: '这是第一重要极限，可由夹逼准则或洛必达法则直接得到结果为 1。',
      createdAt: yesterday,
      updatedAt: yesterday,
      deletedAt: null,
    },
    {
      id: 202,
      bankId: 2,
      type: 'fill',
      content: "函数 $f(x) = e^{2x}$ 的一阶导数 $f'(x) =$ ______。",
      options: null,
      answer: '2e^{2x}',
      analysis: "由复合函数链式求导法则得 $(e^{2x})' = e^{2x} \\cdot (2x)' = 2e^{2x}$。",
      createdAt: yesterday,
      updatedAt: now,
      deletedAt: null,
    },
    {
      id: 203,
      bankId: 2,
      type: 'boolean',
      content: '若随机变量 $X$ 与 $Y$ 相互独立，则必有 $\\mathrm{Cov}(X, Y) = 0$。',
      options: null,
      answer: '正确',
      analysis: '独立必不相关（协方差为 0），但反之不成立。',
      createdAt: now,
      updatedAt: now,
      deletedAt: null,
    },
  ];

  const activityHeatmap: DailyActivityPoint[] = Array.from({ length: 14 }, (_, idx) => {
    const offset = idx - 13;
    const attempts = [4, 7, 3, 9, 6, 0, 11, 8, 5, 10, 6, 12, 9, 7][idx] ?? 5;
    const correct = Math.max(0, attempts - (idx % 3 === 0 ? 2 : 1));
    return {
      date: formatIsoDate(offset),
      attemptCount: attempts,
      correctCount: Math.min(attempts, correct),
    };
  });

  return {
    nextId: 1000,
    changeSeq: 1,
    theme: 'system',
    locale: 'zh-CN',
    wrongBookThreshold: 3,
    draft: null,
    apiConfig: {
      apiKey: '',
      apiKeyPreview: '',
      hasApiKey: false,
      apiUrl: 'https://api.openai.com/v1',
      modelId: 'gpt-4o-mini',
      provider: 'openai',
    },
    apiProfiles: [
      {
        id: 'preview-default',
        name: '浏览器预览默认配置',
        provider: 'openai',
        apiUrl: 'https://api.openai.com/v1',
        modelId: 'gpt-4o-mini',
        apiKeyPreview: '',
        hasApiKey: false,
        isActive: true,
        updatedAt: now,
      },
    ],
    banks,
    questions,
    revisions: [],
    practiceRecords: [
      {
        id: 1,
        bankId: 1,
        total: 6,
        correct: 5,
        wrong: 1,
        accuracy: 83.3,
        createdAt: yesterday,
      },
      {
        id: 2,
        bankId: 2,
        total: 3,
        correct: 2,
        wrong: 1,
        accuracy: 66.7,
        createdAt: now,
      },
    ],
    wrongEntries: [
      {
        questionId: 102,
        bankId: 1,
        wrongCount: 2,
        correctCount: 0,
        addedAt: yesterday,
        lastWrongAt: yesterday,
      },
      {
        questionId: 202,
        bankId: 2,
        wrongCount: 1,
        correctCount: 0,
        addedAt: now,
        lastWrongAt: now,
      },
    ],
    reviewStates: {
      102: {
        questionId: 102,
        stability: 1.8,
        difficulty: 6.2,
        lapses: 1,
        reps: 2,
        consecutiveCorrect: 0,
        state: 'relearning',
        dueAt: yesterday,
        lastReviewAt: twoDaysAgo,
      },
      202: {
        questionId: 202,
        stability: 2.5,
        difficulty: 5.4,
        lapses: 0,
        reps: 1,
        consecutiveCorrect: 1,
        state: 'review',
        dueAt: now,
        lastReviewAt: yesterday,
      },
    },
    knowledgePoints: [
      {
        id: 1,
        bankId: 1,
        parentId: null,
        name: '排序与算法复杂度',
        source: 'manual',
        createdAt: twoDaysAgo,
      },
      {
        id: 2,
        bankId: 1,
        parentId: null,
        name: '操作系统并发与死锁',
        source: 'manual',
        createdAt: twoDaysAgo,
      },
      {
        id: 3,
        bankId: 1,
        parentId: null,
        name: '数据库索引与存储引擎',
        source: 'manual',
        createdAt: twoDaysAgo,
      },
      {
        id: 4,
        bankId: 2,
        parentId: null,
        name: '极限与导数',
        source: 'manual',
        createdAt: yesterday,
      },
    ],
    questionKnowledgeMap: {
      101: [1],
      102: [2],
      103: [3],
      105: [3],
      201: [4],
      202: [4],
    },
    prompts: [
      {
        id: 1,
        name: '通用学习助教',
        content: '你是一位耐心、严谨的学习助教，擅长分步骤讲解错题思路与知识点辨析。',
        isDefault: true,
        createdAt: twoDaysAgo,
        updatedAt: twoDaysAgo,
      },
      {
        id: 2,
        name: '苏格拉底式引导',
        content: '不要直接给最终答案，先提出 1-2 个引导性问题帮助学生自己推导结论。',
        isDefault: false,
        createdAt: yesterday,
        updatedAt: yesterday,
      },
    ],
    chatHistories: [],
    operationLogs: [
      {
        id: 1,
        action: 'browser_preview_init',
        detail: '已载入浏览器预览模式示例题库（数据保存在 localStorage）',
        createdAt: now,
      },
    ],
    activityHeatmap,
    mcpStatus: {
      running: false,
      port: 38421,
      endpoint: 'http://127.0.0.1:38421/mcp',
      token: 'qp_browser_preview_readonly_token',
      requestCount: 0,
    },
    semanticModel: {
      activeBackend: 'ngram',
      modelId: 'qp-local-ngram-v2',
      dimension: 256,
      downloaded: false,
      loaded: false,
      diskSizeBytes: 0,
      expectedSizeBytes: 96267549,
      modelDir: '(browser-preview-virtual)/models/bge-small-zh-v1.5',
    },
  };
}

const stripDeletedAt = ({ deletedAt: _deletedAt, ...question }: StoredQuestion): Question =>
  question;

function buildTypesetPreview(
  bankName: string,
  questions: Question[],
  options: TypesetExportOptions,
): TypesetPreview {
  const title = options.title?.trim() || bankName;
  const typstLines = [
    '// Generated by QuestPilot Browser Preview Mode',
    `#set page(paper: "${options.template === 'b4TwoColumn' ? 'iso-b4' : 'a4'}")`,
    `#align(center)[#text(size: 16pt, weight: "bold")[${title}]]`,
    '',
    ...questions.map((q, idx) => `${idx + 1}. ${q.content}\n// 参考答案：${q.answer}`),
  ];

  const questionHtml = questions
    .map((q, idx) => {
      const opts = Array.isArray(q.options)
        ? `<ul style="list-style:none;padding-left:18px;margin:6px 0;">${q.options
            .map((opt) => {
              const item = opt as { id?: string; text?: string };
              return `<li><strong>${escapeHtml(item.id ?? '')}.</strong> ${escapeHtml(item.text ?? '')}</li>`;
            })
            .join('')}</ul>`
        : '';
      const answerBlock =
        options.answerMode === 'inlineRedAnalysis'
          ? `<div style="margin-top:6px;padding:6px 10px;background:#fef2f2;border-left:3px solid #dc2626;color:#b91c1c;font-size:13px;"><strong>【参考答案】</strong>${escapeHtml(q.answer)}${q.analysis ? `<br/><strong>【解析】</strong>${escapeHtml(q.analysis)}` : ''}</div>`
          : '';
      return `<article style="margin-bottom:16px;padding-bottom:10px;border-bottom:1px solid #e2e8f0;"><p style="margin:0 0 6px;"><strong>${idx + 1}.</strong> ${escapeHtml(q.content)}</p>${opts}${answerBlock}</article>`;
    })
    .join('');

  const htmlDocument = `<!DOCTYPE html><html lang="zh-CN"><head><meta charset="UTF-8"/><title>${escapeHtml(title)}</title><style>body{font-family:system-ui,-apple-system,sans-serif;padding:24px;color:#0f172a;line-height:1.7;}</style></head><body><h1 style="text-align:center;margin:0 0 8px;">${escapeHtml(title)}</h1>${options.subtitle ? `<p style="text-align:center;color:#475569;margin:0 0 18px;">${escapeHtml(options.subtitle)}</p>` : ''}${questionHtml}</body></html>`;

  return {
    typstSource: typstLines.join('\n'),
    htmlDocument,
    questionCount: questions.length,
  };
}

export interface BrowserDevBridge {
  invoke: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
  transformCallback: (callback?: (payload: unknown) => void, once?: boolean) => number;
  unregisterCallback: (id: number) => void;
  unregisterEventListener: (event: string, eventId: number) => void;
  reset: () => void;
  getState: () => BrowserDevState;
}

export function createBrowserDevBridge(storage?: StorageLike): BrowserDevBridge {
  const loadState = (): BrowserDevState => {
    if (!storage) return createInitialState();
    try {
      const raw = storage.getItem(BROWSER_DEV_STORAGE_KEY);
      if (!raw) return createInitialState();
      const parsed = JSON.parse(raw) as Partial<BrowserDevState>;
      const fallback = createInitialState();
      return {
        ...fallback,
        ...parsed,
        banks: Array.isArray(parsed.banks) ? parsed.banks : fallback.banks,
        questions: Array.isArray(parsed.questions) ? parsed.questions : fallback.questions,
      };
    } catch {
      return createInitialState();
    }
  };

  let state: BrowserDevState = loadState();
  let maximized = false;
  let nextCallbackId = 1;
  let nextEventId = 1;
  const callbacks = new Map<number, { fn: (payload: unknown) => void; once: boolean }>();
  const eventListeners = new Map<number, EventListenerEntry>();

  const persist = () => {
    if (!storage) return;
    try {
      storage.setItem(BROWSER_DEV_STORAGE_KEY, JSON.stringify(state));
    } catch {
      // 忽略私密模式/配额异常
    }
  };

  const emitEvent = (event: string, payload: unknown) => {
    for (const listener of Array.from(eventListeners.values())) {
      if (listener.event !== event) continue;
      const entry = callbacks.get(listener.callbackId);
      if (!entry) continue;
      if (entry.once) {
        callbacks.delete(listener.callbackId);
        eventListeners.delete(listener.eventId);
      }
      entry.fn({ event, id: listener.eventId, payload });
    }
  };

  const recordLog = (action: string, detail: string) => {
    state.operationLogs.unshift({
      id: state.nextId++,
      action,
      detail,
      createdAt: formatDateTime(0),
    });
    if (state.operationLogs.length > 100) {
      state.operationLogs.length = 100;
    }
  };

  const emitDbChanged = (tableName: string, pk: number, op: string) => {
    const seq = ++state.changeSeq;
    const change: ChangeEvent = {
      seq,
      tableName,
      pk,
      op,
      createdAt: formatDateTime(0),
    };
    const batch: DbChangedBatch = { latestSeq: seq, events: [change] };
    emitEvent('db-changed-event', batch);
  };

  const activeQuestions = (bankId?: number | null): StoredQuestion[] =>
    state.questions.filter(
      (q) => q.deletedAt === null && (bankId == null ? true : q.bankId === bankId),
    );

  const bankWithCount = (bank: QuestionBank): QuestionBank => ({
    ...bank,
    questionCount: activeQuestions(bank.id).length,
  });

  const emitToChannel = (channelArg: unknown, message: unknown) => {
    if (channelArg && typeof channelArg === 'object') {
      const maybeChannel = channelArg as {
        onmessage?: (msg: unknown) => void;
        toJSON?: () => string;
      };
      if (typeof maybeChannel.onmessage === 'function') {
        maybeChannel.onmessage(message);
        return;
      }
      if (typeof maybeChannel.toJSON === 'function') {
        const serialized = maybeChannel.toJSON();
        const match = serialized.match(/^__CHANNEL__:(\d+)$/);
        if (match) {
          callbacks.get(Number(match[1]))?.fn({ message });
        }
      }
    }
  };

  const invoke = async (cmd: string, args: Record<string, unknown> = {}): Promise<unknown> => {
    switch (cmd) {
      // ==================== Tauri Window & Event Plugins ====================
      case 'plugin:window|is_maximized':
        return maximized;
      case 'plugin:window|toggle_maximize':
        maximized = !maximized;
        return null;
      case 'plugin:window|maximize':
        maximized = true;
        return null;
      case 'plugin:window|unmaximize':
        maximized = false;
        return null;
      case 'plugin:window|minimize':
      case 'plugin:window|close':
      case 'plugin:window|start_dragging':
        return null;
      case 'plugin:event|listen': {
        const event = String(args.event ?? '');
        const callbackId = Number(args.handler ?? 0);
        const eventId = nextEventId++;
        eventListeners.set(eventId, { eventId, event, callbackId });
        return eventId;
      }
      case 'plugin:event|unlisten': {
        const eventId = Number(args.eventId ?? 0);
        eventListeners.delete(eventId);
        return null;
      }
      case 'plugin:event|emit': {
        emitEvent(String(args.event ?? ''), args.payload);
        return null;
      }

      // ==================== 题库管理 ====================
      case 'question_bank_get_all':
        return state.banks.map(bankWithCount);
      case 'question_bank_get_by_id': {
        const found = state.banks.find((b) => b.id === Number(args.id));
        return found ? bankWithCount(found) : null;
      }
      case 'question_bank_create': {
        const input = args.data as CreateQuestionBankInput;
        const now = formatDateTime(0);
        const created: QuestionBank = {
          id: state.nextId++,
          name: input.name.trim(),
          description: input.description ?? null,
          createdAt: now,
          updatedAt: now,
          questionCount: 0,
        };
        state.banks.unshift(created);
        recordLog('create_bank', `创建题库「${created.name}」`);
        persist();
        emitDbChanged('banks', created.id, 'insert');
        return created;
      }
      case 'question_bank_update': {
        const id = Number(args.id);
        const input = args.data as CreateQuestionBankInput;
        const idx = state.banks.findIndex((b) => b.id === id);
        if (idx < 0) return null;
        const updated: QuestionBank = {
          ...state.banks[idx],
          name: input.name.trim(),
          description: input.description ?? null,
          updatedAt: formatDateTime(0),
        };
        state.banks[idx] = updated;
        recordLog('update_bank', `更新题库「${updated.name}」`);
        persist();
        emitDbChanged('banks', id, 'update');
        return bankWithCount(updated);
      }
      case 'question_bank_delete': {
        const id = Number(args.id);
        const existing = state.banks.find((b) => b.id === id);
        state.banks = state.banks.filter((b) => b.id !== id);
        state.questions = state.questions.filter((q) => q.bankId !== id);
        state.wrongEntries = state.wrongEntries.filter((w) => w.bankId !== id);
        recordLog('delete_bank', `删除题库「${existing?.name ?? id}」`);
        persist();
        emitDbChanged('banks', id, 'delete');
        return null;
      }

      // ==================== 题目管理 ====================
      case 'question_create': {
        const input = args.data as CreateQuestionInput;
        const bankId = Number(args.bankId);
        const now = formatDateTime(0);
        const created: StoredQuestion = {
          id: state.nextId++,
          bankId,
          type: input.type,
          content: input.content,
          options: input.options ?? null,
          answer: input.answer,
          analysis: input.analysis ?? null,
          createdAt: now,
          updatedAt: now,
          deletedAt: null,
        };
        state.questions.unshift(created);
        recordLog('create_question', `向题库 #${bankId} 新增 1 道题目`);
        persist();
        emitDbChanged('questions', created.id, 'insert');
        return stripDeletedAt(created);
      }
      case 'question_create_batch':
      case 'csv_import': {
        const bankId = Number(args.bankId);
        const list = Array.isArray(args.questions) ? (args.questions as CreateQuestionInput[]) : [];
        const now = formatDateTime(0);
        let success = 0;
        for (const item of list) {
          if (!item?.content?.trim()) continue;
          state.questions.unshift({
            id: state.nextId++,
            bankId,
            type: item.type || 'single',
            content: item.content,
            options: item.options ?? null,
            answer: item.answer ?? '',
            analysis: item.analysis ?? null,
            createdAt: now,
            updatedAt: now,
            deletedAt: null,
          });
          success += 1;
        }
        recordLog('batch_import', `批量导入 ${success} 道题目到题库 #${bankId}`);
        persist();
        emitDbChanged('questions', bankId, 'insert');
        const result: ImportResult = {
          success,
          failed: Math.max(0, list.length - success),
          errors: [],
        };
        return result;
      }
      case 'question_get_by_bank_id': {
        const bankId = Number(args.bankId);
        const page = Math.max(1, Number(args.page ?? 1));
        const pageSize = Math.max(1, Number(args.pageSize ?? 20));
        const qType = args.questionType ? String(args.questionType) : null;
        const filtered = activeQuestions(bankId).filter((q) => (qType ? q.type === qType : true));
        const start = (page - 1) * pageSize;
        const pageResult: PaginatedQuestions = {
          data: filtered.slice(start, start + pageSize).map(stripDeletedAt),
          total: filtered.length,
          page,
          pageSize,
          totalPages: Math.ceil(filtered.length / pageSize),
        };
        return pageResult;
      }
      case 'question_get_random': {
        const bankId = Number(args.bankId);
        const limit = args.limit ? Number(args.limit) : 20;
        const qType = args.questionType ? String(args.questionType) : null;
        const pool = activeQuestions(bankId)
          .filter((q) => (qType ? q.type === qType : true))
          .map(stripDeletedAt);
        return pool.slice(0, limit);
      }
      case 'question_get_by_id': {
        const found = state.questions.find((q) => q.id === Number(args.id) && q.deletedAt === null);
        return found ? stripDeletedAt(found) : null;
      }
      case 'question_update': {
        const id = Number(args.id);
        const input = args.data as Partial<CreateQuestionInput>;
        const idx = state.questions.findIndex((q) => q.id === id);
        if (idx < 0) return null;
        const prev = state.questions[idx];
        const prevRevCount = state.revisions.filter((r) => r.questionId === id).length;
        state.revisions.unshift({
          id: state.nextId++,
          questionId: id,
          version: prevRevCount + 1,
          snapshot: stripDeletedAt(prev) as unknown as JsonValue,
          createdAt: formatDateTime(0),
        });
        const updated: StoredQuestion = {
          ...prev,
          type: input.type ?? prev.type,
          content: input.content ?? prev.content,
          options: input.options !== undefined ? input.options : prev.options,
          answer: input.answer ?? prev.answer,
          analysis: input.analysis !== undefined ? input.analysis : prev.analysis,
          updatedAt: formatDateTime(0),
        };
        state.questions[idx] = updated;
        recordLog('update_question', `编辑题目 #${id}`);
        persist();
        emitDbChanged('questions', id, 'update');
        return stripDeletedAt(updated);
      }
      case 'question_delete': {
        const ids = new Set(Array.isArray(args.ids) ? (args.ids as number[]).map(Number) : []);
        const now = formatDateTime(0);
        for (const q of state.questions) {
          if (ids.has(q.id)) q.deletedAt = now;
        }
        state.wrongEntries = state.wrongEntries.filter((w) => !ids.has(w.questionId));
        recordLog('delete_question', `移入回收站 ${ids.size} 道题目`);
        persist();
        emitDbChanged('questions', 0, 'delete');
        return null;
      }
      case 'question_restore': {
        const ids = new Set(Array.isArray(args.ids) ? (args.ids as number[]).map(Number) : []);
        let restored = 0;
        for (const q of state.questions) {
          if (ids.has(q.id) && q.deletedAt !== null) {
            q.deletedAt = null;
            restored += 1;
          }
        }
        persist();
        emitDbChanged('questions', 0, 'update');
        return restored;
      }
      case 'question_list_trash': {
        const bankId = args.bankId != null ? Number(args.bankId) : null;
        return state.questions
          .filter((q) => q.deletedAt !== null && (bankId == null || q.bankId === bankId))
          .map(stripDeletedAt);
      }
      case 'question_list_revisions': {
        const qId = Number(args.questionId);
        return state.revisions.filter((r) => r.questionId === qId);
      }
      case 'question_search': {
        const bankId = Number(args.bankId);
        const keyword = String(args.keyword ?? '')
          .trim()
          .toLowerCase();
        const page = Math.max(1, Number(args.page ?? 1));
        const pageSize = Math.max(1, Number(args.pageSize ?? 20));
        const qType = args.questionType ? String(args.questionType) : null;
        const filtered = activeQuestions(bankId).filter((q) => {
          if (qType && q.type !== qType) return false;
          if (!keyword) return true;
          return (
            q.content.toLowerCase().includes(keyword) ||
            q.answer.toLowerCase().includes(keyword) ||
            (q.analysis?.toLowerCase().includes(keyword) ?? false)
          );
        });
        const start = (page - 1) * pageSize;
        const pageResult: PaginatedQuestions = {
          data: filtered.slice(start, start + pageSize).map(stripDeletedAt),
          total: filtered.length,
          page,
          pageSize,
          totalPages: Math.ceil(filtered.length / pageSize),
        };
        return pageResult;
      }
      case 'question_find_duplicates': {
        const bankId = Number(args.bankId);
        const byStem = new Map<string, StoredQuestion[]>();
        for (const q of activeQuestions(bankId)) {
          const key = q.content.trim().toLowerCase();
          const bucket = byStem.get(key) ?? [];
          bucket.push(q);
          byStem.set(key, bucket);
        }
        const groups = Array.from(byStem.values())
          .filter((items) => items.length > 1)
          .map((items) => ({
            keepId: items[0].id,
            duplicateIds: items.slice(1).map((i) => i.id),
            sampleContent: items[0].content,
            count: items.length,
          }));
        const result: DedupResult = {
          groups,
          totalDuplicateCount: groups.reduce((acc, g) => acc + g.duplicateIds.length, 0),
        };
        return result;
      }
      case 'question_find_semantic_duplicates': {
        const threshold = Number(args.threshold ?? 0.72);
        const result: SemanticDedupResult = { groups: [], totalDuplicateCount: 0, threshold };
        return result;
      }
      case 'question_find_similar': {
        const targetId = Number(args.questionId);
        const limit = Number(args.limit ?? 5);
        const target = state.questions.find((q) => q.id === targetId);
        const list: SimilarQuestion[] = activeQuestions(target?.bankId)
          .filter((q) => q.id !== targetId)
          .slice(0, limit)
          .map((q, idx) => ({
            question: stripDeletedAt(q),
            similarity: Number((0.78 - idx * 0.08).toFixed(2)),
          }));
        return list;
      }
      case 'question_search_semantic': {
        const query = String(args.query ?? '')
          .trim()
          .toLowerCase();
        const bankId = args.bankId != null ? Number(args.bankId) : null;
        const limit = Number(args.limit ?? 10);
        const matches: SimilarQuestion[] = activeQuestions(bankId)
          .filter(
            (q) =>
              !query ||
              q.content.toLowerCase().includes(query) ||
              (q.analysis?.toLowerCase().includes(query) ?? false),
          )
          .slice(0, limit)
          .map((q, idx) => ({
            question: stripDeletedAt(q),
            similarity: Number((0.88 - idx * 0.05).toFixed(2)),
          }));
        return matches;
      }

      // ==================== 统计与仪表盘 ====================
      case 'stats_get_dashboard': {
        const all = activeQuestions();
        const todayPrefix = formatIsoDate(0);
        const typeCounts = new Map<string, number>();
        for (const q of all) {
          typeCounts.set(q.type, (typeCounts.get(q.type) ?? 0) + 1);
        }
        const stats: DashboardStats = {
          totalQuestions: all.length,
          todayQuestions: all.filter((q) => q.createdAt.startsWith(todayPrefix)).length,
          weekQuestions: all.length,
          typeDistribution: Array.from(typeCounts.entries()).map(([type, count]) => ({
            type,
            count,
          })),
        };
        return stats;
      }
      case 'stats_get_operation_logs': {
        const limit = Number(args.limit ?? 10);
        return state.operationLogs.slice(0, limit);
      }
      case 'stats_get_type_distribution': {
        const bankId = args.bankId != null ? Number(args.bankId) : null;
        const counts = new Map<string, number>();
        for (const q of activeQuestions(bankId)) {
          counts.set(q.type, (counts.get(q.type) ?? 0) + 1);
        }
        return Array.from(counts.entries()).map(([type, count]) => ({ type, count }));
      }
      case 'stats_get_activity_heatmap': {
        const days = Number(args.days ?? 90);
        return state.activityHeatmap.slice(-days);
      }

      // ==================== 练习与错题本 ====================
      case 'practice_save_record': {
        const rec = args.record as PracticeRecordInput;
        const created: PracticeRecord = {
          id: state.nextId++,
          bankId: rec.bankId,
          total: rec.total,
          correct: rec.correct,
          wrong: rec.wrong,
          accuracy: rec.accuracy,
          createdAt: formatDateTime(0),
        };
        state.practiceRecords.unshift(created);
        const today = formatIsoDate(0);
        const todayPoint = state.activityHeatmap.find((p) => p.date === today);
        if (todayPoint) {
          todayPoint.attemptCount += rec.total;
          todayPoint.correctCount += rec.correct;
        } else {
          state.activityHeatmap.push({
            date: today,
            attemptCount: rec.total,
            correctCount: rec.correct,
          });
        }
        recordLog('practice', `完成练习 ${rec.total} 题，正确率 ${rec.accuracy.toFixed(1)}%`);
        persist();
        emitDbChanged('practice_sessions', created.id, 'insert');
        return { success: true };
      }
      case 'practice_get_records': {
        const bankId = Number(args.bankId);
        const limit = Number(args.limit ?? 20);
        return state.practiceRecords.filter((r) => r.bankId === bankId).slice(0, limit);
      }
      case 'practice_get_all_stats': {
        const stats: PracticeStats[] = state.banks.map((bank) => {
          const recs = state.practiceRecords.filter((r) => r.bankId === bank.id);
          const avgAccuracy = recs.length
            ? Number((recs.reduce((acc, r) => acc + r.accuracy, 0) / recs.length).toFixed(1))
            : 0;
          return {
            bankId: bank.id,
            bankName: bank.name,
            practiceCount: recs.length,
            avgAccuracy,
            lastPractice: recs[0]?.createdAt ?? null,
          };
        });
        return stats;
      }
      case 'wrong_book_get_counts_by_bank': {
        const counts = new Map<number, number>();
        for (const entry of state.wrongEntries) {
          counts.set(entry.bankId, (counts.get(entry.bankId) ?? 0) + 1);
        }
        const list: WrongBookCount[] = Array.from(counts.entries()).map(([bankId, count]) => ({
          bankId,
          count,
        }));
        return list;
      }
      case 'wrong_book_get_items': {
        const bankId = args.bankId != null ? Number(args.bankId) : null;
        const page = Math.max(1, Number(args.page ?? 1));
        const pageSize = Math.max(1, Number(args.pageSize ?? 20));
        const items: WrongBookItem[] = state.wrongEntries
          .filter((e) => (bankId == null ? true : e.bankId === bankId))
          .map((entry) => {
            const q = state.questions.find(
              (item) => item.id === entry.questionId && item.deletedAt === null,
            );
            return q ? { ...entry, question: stripDeletedAt(q) } : null;
          })
          .filter((item): item is WrongBookItem => item !== null);
        const start = (page - 1) * pageSize;
        const result: PaginatedWrongBookItems = {
          data: items.slice(start, start + pageSize),
          total: items.length,
          page,
          pageSize,
          totalPages: Math.ceil(items.length / pageSize),
        };
        return result;
      }
      case 'wrong_book_get_random_questions': {
        const bankId = args.bankId != null ? Number(args.bankId) : null;
        const limit = Number(args.limit ?? 20);
        return state.wrongEntries
          .filter((e) => (bankId == null ? true : e.bankId === bankId))
          .map((e) => state.questions.find((q) => q.id === e.questionId && q.deletedAt === null))
          .filter((q): q is StoredQuestion => q !== undefined)
          .slice(0, limit)
          .map(stripDeletedAt);
      }
      case 'wrong_book_update_from_practice': {
        const results = Array.isArray(args.results)
          ? (args.results as WrongBookPracticeResult[])
          : [];
        const threshold = Number(args.threshold ?? state.wrongBookThreshold);
        const now = formatDateTime(0);
        for (const item of results) {
          const idx = state.wrongEntries.findIndex((e) => e.questionId === item.questionId);
          if (!item.isCorrect) {
            if (idx >= 0) {
              state.wrongEntries[idx].wrongCount += 1;
              state.wrongEntries[idx].correctCount = 0;
              state.wrongEntries[idx].lastWrongAt = now;
            } else {
              state.wrongEntries.unshift({
                questionId: item.questionId,
                bankId: item.bankId,
                wrongCount: 1,
                correctCount: 0,
                addedAt: now,
                lastWrongAt: now,
              });
            }
          } else if (idx >= 0) {
            state.wrongEntries[idx].correctCount += 1;
            if (state.wrongEntries[idx].correctCount >= threshold) {
              state.wrongEntries.splice(idx, 1);
            }
          }
        }
        persist();
        emitDbChanged('review_states', 0, 'update');
        return { success: true };
      }
      case 'wrong_book_remove_item': {
        const qId = Number(args.questionId);
        state.wrongEntries = state.wrongEntries.filter((e) => e.questionId !== qId);
        persist();
        emitDbChanged('review_states', qId, 'delete');
        return { success: true };
      }
      case 'wrong_book_clear': {
        const bankId = args.bankId != null ? Number(args.bankId) : null;
        state.wrongEntries =
          bankId == null ? [] : state.wrongEntries.filter((e) => e.bankId !== bankId);
        persist();
        emitDbChanged('review_states', 0, 'delete');
        return { success: true };
      }

      // ==================== FSRS 复习与知识点 ====================
      case 'review_get_due_queue': {
        const bankId = args.bankId != null ? Number(args.bankId) : null;
        const limit = Number(args.limit ?? 30);
        const nowStr = formatDateTime(0);
        const queue: DueReviewItem[] = [];
        for (const rs of Object.values(state.reviewStates)) {
          if (rs.dueAt > nowStr) continue;
          const q = state.questions.find(
            (item) =>
              item.id === rs.questionId &&
              item.deletedAt === null &&
              (bankId == null || item.bankId === bankId),
          );
          if (!q) continue;
          queue.push({
            question: stripDeletedAt(q),
            reviewState: rs,
            retrievability: 0.86,
          });
          if (queue.length >= limit) break;
        }
        return queue;
      }
      case 'review_submit_rating': {
        const qId = Number(args.questionId);
        const rating = String(args.rating ?? 'good') as FsrsRating;
        const prev = state.reviewStates[qId] ?? {
          questionId: qId,
          stability: 1.0,
          difficulty: 5.0,
          lapses: 0,
          reps: 0,
          consecutiveCorrect: 0,
          state: 'new' as const,
          dueAt: formatDateTime(0),
          lastReviewAt: null,
        };
        const intervalDays =
          rating === 'again' ? 0 : rating === 'hard' ? 2 : rating === 'easy' ? 7 : 4;
        const next: ReviewState = {
          ...prev,
          stability: Number(((prev.stability ?? 1) + (rating === 'again' ? 0 : 1.4)).toFixed(2)),
          lapses: prev.lapses + (rating === 'again' ? 1 : 0),
          reps: prev.reps + 1,
          consecutiveCorrect: rating === 'again' ? 0 : prev.consecutiveCorrect + 1,
          state: rating === 'again' ? 'relearning' : 'review',
          dueAt: formatDateTime(intervalDays),
          lastReviewAt: formatDateTime(0),
        };
        state.reviewStates[qId] = next;
        persist();
        emitDbChanged('review_states', qId, 'update');
        const outcome: FsrsReviewOutcome = {
          state: next,
          intervalDays,
          retrievability: rating === 'again' ? 0.55 : 0.92,
        };
        return outcome;
      }
      case 'review_get_forecast': {
        const days = Number(args.days ?? 14);
        const list: FsrsForecastDay[] = Array.from({ length: days }, (_, idx) => ({
          date: formatIsoDate(idx),
          dueCount: idx === 0 ? Object.keys(state.reviewStates).length : (idx % 3) + 1,
        }));
        return list;
      }
      case 'review_optimize_parameters':
        return {
          weights: Array(19).fill(1),
          sampleCount: 16,
          initialLoss: 0.45,
          optimizedLoss: 0.34,
        };
      case 'knowledge_point_list': {
        const bankId = Number(args.bankId);
        return state.knowledgePoints.filter((kp) => kp.bankId === bankId);
      }
      case 'knowledge_point_create': {
        const created: KnowledgePoint = {
          id: state.nextId++,
          bankId: Number(args.bankId),
          parentId: args.parentId != null ? Number(args.parentId) : null,
          name: String(args.name ?? '').trim(),
          source: 'manual',
          createdAt: formatDateTime(0),
        };
        state.knowledgePoints.push(created);
        persist();
        emitDbChanged('knowledge_points', created.id, 'insert');
        return created;
      }
      case 'knowledge_point_rename': {
        const id = Number(args.id);
        const name = String(args.name ?? '').trim();
        const found = state.knowledgePoints.find((kp) => kp.id === id);
        if (!found) throw new Error('知识点不存在');
        found.name = name;
        found.source = 'manual';
        persist();
        emitDbChanged('knowledge_points', id, 'update');
        return found;
      }
      case 'knowledge_point_merge': {
        const sourceId = Number(args.sourceId);
        const targetId = Number(args.targetId);
        const target = state.knowledgePoints.find((kp) => kp.id === targetId);
        if (!target) throw new Error('目标知识点不存在');
        for (const [qIdStr, kpIds] of Object.entries(state.questionKnowledgeMap)) {
          if (kpIds.includes(sourceId)) {
            state.questionKnowledgeMap[Number(qIdStr)] = Array.from(
              new Set([...kpIds.filter((x) => x !== sourceId), targetId]),
            );
          }
        }
        target.source = 'manual';
        state.knowledgePoints = state.knowledgePoints.filter((kp) => kp.id !== sourceId);
        persist();
        emitDbChanged('knowledge_points', targetId, 'update');
        return target;
      }
      case 'knowledge_point_delete': {
        const id = Number(args.id);
        state.knowledgePoints = state.knowledgePoints.filter((kp) => kp.id !== id);
        for (const [qIdStr, kpIds] of Object.entries(state.questionKnowledgeMap)) {
          state.questionKnowledgeMap[Number(qIdStr)] = kpIds.filter((x) => x !== id);
        }
        persist();
        emitDbChanged('knowledge_points', id, 'delete');
        return { success: true };
      }
      case 'knowledge_point_link_question': {
        const qId = Number(args.questionId);
        const kpIds = Array.isArray(args.kpIds) ? (args.kpIds as number[]).map(Number) : [];
        state.questionKnowledgeMap[qId] = kpIds;
        persist();
        emitDbChanged('knowledge_points', qId, 'update');
        return { success: true };
      }
      case 'knowledge_point_list_question_links': {
        const bankId = Number(args.bankId);
        const bankKps = new Map(
          state.knowledgePoints.filter((kp) => kp.bankId === bankId).map((kp) => [kp.id, kp]),
        );
        const links: Array<{ questionId: number; kpId: number; kpName: string; source: string }> =
          [];
        for (const [qIdStr, kpIds] of Object.entries(state.questionKnowledgeMap)) {
          for (const kpId of kpIds) {
            const kp = bankKps.get(kpId);
            if (kp) {
              links.push({
                questionId: Number(qIdStr),
                kpId,
                kpName: kp.name,
                source: kp.source || 'manual',
              });
            }
          }
        }
        return links;
      }
      case 'knowledge_point_get_bank_overview': {
        const bankId = Number(args.bankId);
        const bankQs = state.questions.filter((q) => q.bankId === bankId && !q.deletedAt);
        const bankKps = state.knowledgePoints.filter((kp) => kp.bankId === bankId);
        const bankKpIds = new Set(bankKps.map((kp) => kp.id));
        const linked = bankQs.filter((q) =>
          (state.questionKnowledgeMap[q.id] ?? []).some((id) => bankKpIds.has(id)),
        ).length;
        return {
          bankId,
          totalQuestions: bankQs.length,
          linkedQuestions: linked,
          unlinkedQuestions: Math.max(0, bankQs.length - linked),
          manualPointCount: bankKps.filter((kp) => kp.source === 'manual').length,
          autoAiPointCount: bankKps.filter((kp) => kp.source === 'auto_ai').length,
          autoLocalPointCount: bankKps.filter((kp) => kp.source === 'auto_local').length,
        };
      }
      case 'knowledge_point_auto_classify_local': {
        const bankId = Number(args.bankId);
        const bankQs = state.questions.filter((q) => q.bankId === bankId && !q.deletedAt);
        let bankKps = state.knowledgePoints.filter((kp) => kp.bankId === bankId);
        let createdPoints = 0;
        if (bankKps.length === 0 && bankQs.length > 0) {
          const kp: KnowledgePoint = {
            id: state.nextId++,
            bankId,
            parentId: null,
            name: '核心专题',
            source: 'auto_local',
            createdAt: formatDateTime(0),
          };
          state.knowledgePoints.push(kp);
          bankKps = [kp];
          createdPoints = 1;
        }
        let linked = 0;
        for (const q of bankQs) {
          if (!state.questionKnowledgeMap[q.id]?.length && bankKps[0]) {
            state.questionKnowledgeMap[q.id] = [bankKps[0].id];
            linked += 1;
          }
        }
        persist();
        emitDbChanged('knowledge_points', bankId, 'update');
        return {
          bankId,
          mode: 'auto_local',
          createdPoints,
          linkedQuestions: linked,
          skippedManualQuestions: 0,
          replayedPoints: bankKps.length,
        };
      }
      case 'knowledge_point_apply_ai_taxonomy': {
        const bankId = Number(args.bankId);
        const assignments = Array.isArray(args.assignments)
          ? (args.assignments as Array<{ kpName: string; questionIds: number[] }>)
          : [];
        let createdPoints = 0;
        let linkedQuestions = 0;
        for (const item of assignments) {
          const name = String(item.kpName || '').trim();
          if (!name) continue;
          let kp = state.knowledgePoints.find(
            (x) => x.bankId === bankId && x.name.toLowerCase() === name.toLowerCase(),
          );
          if (!kp) {
            kp = {
              id: state.nextId++,
              bankId,
              parentId: null,
              name,
              source: 'auto_ai',
              createdAt: formatDateTime(0),
            };
            state.knowledgePoints.push(kp);
            createdPoints += 1;
          }
          for (const qId of item.questionIds ?? []) {
            state.questionKnowledgeMap[qId] = [kp.id];
            linkedQuestions += 1;
          }
        }
        persist();
        emitDbChanged('knowledge_points', bankId, 'update');
        return {
          bankId,
          mode: 'auto_ai',
          createdPoints,
          linkedQuestions,
          skippedManualQuestions: 0,
          replayedPoints: state.knowledgePoints.filter((k) => k.bankId === bankId).length,
        };
      }
      case 'knowledge_point_get_mastery': {
        const bankId = args.bankId != null ? Number(args.bankId) : null;
        const mastery: KnowledgeMastery[] = state.knowledgePoints
          .filter((kp) => (bankId == null ? true : kp.bankId === bankId))
          .map((kp, idx) => {
            const linkedCount = Object.values(state.questionKnowledgeMap).filter((ids) =>
              ids.includes(kp.id),
            ).length;
            return {
              kpId: kp.id,
              bankId: kp.bankId,
              name: kp.name,
              source: kp.source || 'manual',
              pMastered: Number((0.55 + ((idx * 13) % 35) / 100).toFixed(2)),
              evidenceCount: Math.max(1, linkedCount * 2),
              questionCount: Math.max(1, linkedCount),
              updatedAt: formatDateTime(0),
            };
          });
        return mastery;
      }
      case 'settings_get_auto_knowledge_ai_enabled':
        return true;
      case 'settings_set_auto_knowledge_ai_enabled':
        return Boolean(args.enabled);

      // ==================== 设置、配置与草稿 ====================
      case 'settings_get_theme':
        return state.theme;
      case 'settings_set_theme': {
        const next = String(args.theme ?? 'system');
        if (next === 'light' || next === 'dark' || next === 'system') {
          state.theme = next;
          persist();
          emitDbChanged('settings', 0, 'update');
        }
        return null;
      }
      case 'settings_get_locale':
        return state.locale;
      case 'settings_set_locale': {
        const next = String(args.locale ?? 'zh-CN');
        if (next === 'zh-CN' || next === 'en-US') {
          state.locale = next;
          persist();
          emitDbChanged('settings', 0, 'update');
        }
        return null;
      }
      case 'settings_get_wrong_book_threshold':
        return state.wrongBookThreshold;
      case 'settings_set_wrong_book_threshold': {
        state.wrongBookThreshold = Math.max(1, Number(args.threshold ?? 3));
        persist();
        return null;
      }
      case 'settings_get_api_config':
        return state.apiConfig;
      case 'settings_set_api_config': {
        const cfg = args.config as ApiConfig;
        const hasKey = Boolean(cfg.apiKey?.trim());
        state.apiConfig = {
          apiKey: '',
          apiKeyPreview: hasKey ? maskApiKey(cfg.apiKey) : state.apiConfig.apiKeyPreview,
          hasApiKey: hasKey || state.apiConfig.hasApiKey,
          apiUrl: cfg.apiUrl,
          modelId: cfg.modelId,
          provider: cfg.provider,
        };
        persist();
        return { success: true };
      }
      case 'settings_list_api_profiles':
        return state.apiProfiles;
      case 'settings_save_api_profile': {
        const input = args.input as SaveApiProfileInput;
        const id = input.id?.trim() || `profile-${state.nextId++}`;
        const existing = state.apiProfiles.find((p) => p.id === id);
        const hasKey = Boolean(input.apiKey?.trim() || existing?.hasApiKey);
        const profile: PublicApiProfile = {
          id,
          name: input.name.trim() || input.modelId,
          provider: input.provider,
          apiUrl: input.apiUrl,
          modelId: input.modelId,
          apiKeyPreview: input.apiKey?.trim()
            ? maskApiKey(input.apiKey)
            : (existing?.apiKeyPreview ?? ''),
          hasApiKey: hasKey,
          isActive: Boolean(input.activate ?? existing?.isActive ?? false),
          updatedAt: formatDateTime(0),
        };
        if (profile.isActive) {
          for (const p of state.apiProfiles) p.isActive = false;
          state.apiConfig = {
            apiKey: '',
            apiKeyPreview: profile.apiKeyPreview,
            hasApiKey: profile.hasApiKey,
            apiUrl: profile.apiUrl,
            modelId: profile.modelId,
            provider: profile.provider,
          };
        }
        const idx = state.apiProfiles.findIndex((p) => p.id === id);
        if (idx >= 0) {
          state.apiProfiles[idx] = profile;
        } else {
          state.apiProfiles.push(profile);
        }
        persist();
        return profile;
      }
      case 'settings_activate_api_profile': {
        const profileId = String(args.profileId ?? '');
        for (const p of state.apiProfiles) {
          p.isActive = p.id === profileId;
          if (p.isActive) {
            state.apiConfig = {
              apiKey: '',
              apiKeyPreview: p.apiKeyPreview,
              hasApiKey: p.hasApiKey,
              apiUrl: p.apiUrl,
              modelId: p.modelId,
              provider: p.provider,
            };
          }
        }
        persist();
        return state.apiConfig;
      }
      case 'settings_delete_api_profile': {
        const profileId = String(args.profileId ?? '');
        state.apiProfiles = state.apiProfiles.filter((p) => p.id !== profileId);
        persist();
        return state.apiProfiles;
      }
      case 'settings_test_api_connection':
        return {
          success: true,
          message: '浏览器预览模式：已模拟 API 连接检查成功（实际发请求请使用桌面端）',
        };
      case 'draft_save': {
        state.draft = (args.data as JsonValue) ?? null;
        persist();
        return { success: true };
      }
      case 'draft_load':
        return state.draft;
      case 'draft_clear': {
        state.draft = null;
        persist();
        return { success: true };
      }

      // ==================== Prompt & 聊天历史 ====================
      case 'prompt_get_all':
        return state.prompts;
      case 'prompt_get_by_id':
        return state.prompts.find((p) => p.id === Number(args.id)) ?? null;
      case 'prompt_create': {
        const input = args.data as CreatePromptInput;
        const now = formatDateTime(0);
        const created: Prompt = {
          id: state.nextId++,
          name: input.name.trim(),
          content: input.content,
          isDefault: false,
          createdAt: now,
          updatedAt: now,
        };
        state.prompts.push(created);
        persist();
        emitDbChanged('ai_prompts', created.id, 'insert');
        return created;
      }
      case 'prompt_update': {
        const id = Number(args.id);
        const input = args.data as CreatePromptInput;
        const idx = state.prompts.findIndex((p) => p.id === id);
        if (idx < 0) return null;
        const updated: Prompt = {
          ...state.prompts[idx],
          name: input.name.trim(),
          content: input.content,
          updatedAt: formatDateTime(0),
        };
        state.prompts[idx] = updated;
        persist();
        emitDbChanged('ai_prompts', id, 'update');
        return updated;
      }
      case 'prompt_delete': {
        const id = Number(args.id);
        state.prompts = state.prompts.filter((p) => p.id !== id || p.isDefault);
        persist();
        emitDbChanged('ai_prompts', id, 'delete');
        return { success: true };
      }
      case 'chat_history_save': {
        const input = args.data as ChatHistoryInput;
        const now = formatDateTime(0);
        const created: ChatHistory = {
          id: state.nextId++,
          title: input.title?.trim() || '浏览器预览对话',
          messages: input.messages ?? [],
          promptId: input.promptId ?? null,
          createdAt: now,
          updatedAt: now,
        };
        state.chatHistories.unshift(created);
        persist();
        emitDbChanged('chat_threads', created.id, 'insert');
        return created;
      }
      case 'chat_history_update': {
        const id = Number(args.id);
        const idx = state.chatHistories.findIndex((c) => c.id === id);
        if (idx < 0) return null;
        state.chatHistories[idx] = {
          ...state.chatHistories[idx],
          messages: (args.messages as JsonValue) ?? [],
          updatedAt: formatDateTime(0),
        };
        persist();
        emitDbChanged('chat_threads', id, 'update');
        return state.chatHistories[idx];
      }
      case 'chat_history_get_all': {
        const limit = Number(args.limit ?? 50);
        return state.chatHistories.slice(0, limit);
      }
      case 'chat_history_get_by_id':
        return state.chatHistories.find((c) => c.id === Number(args.id)) ?? null;
      case 'chat_history_delete': {
        const id = Number(args.id);
        state.chatHistories = state.chatHistories.filter((c) => c.id !== id);
        persist();
        emitDbChanged('chat_threads', id, 'delete');
        return { success: true };
      }

      // ==================== AI / 排版 / 维护 / 系统模拟 ====================
      case 'ai_get_runtime_target':
        return null;
      case 'ai_prepare_chat_context':
        return {
          provider: state.apiConfig.provider,
          apiUrl: state.apiConfig.apiUrl,
          modelId: state.apiConfig.modelId,
          systemPrompt: '你是 QuestPilot 浏览器预览模式助教。',
          contextSummary: {
            enabled: true,
            bankCount: state.banks.length,
            totalQuestions: activeQuestions().length,
            wrongCount: state.wrongEntries.length,
            dueReviewCount: Object.keys(state.reviewStates).length,
            matchedQuestionCount: Math.min(3, activeQuestions().length),
            focusedBankName: state.banks[0]?.name ?? null,
          },
        };
      case 'ai_chat': {
        const messages = Array.isArray(args.messages)
          ? (args.messages as Array<{ content?: string }>)
          : [];
        const lastUserText = messages[messages.length - 1]?.content?.trim() ?? '';
        return {
          content: `【浏览器预览模式模拟回复】已收到你的问题：「${lastUserText || '你好'}」。\n\n当前为纯前端浏览器预览运行时（无需编译 Rust 后端），题库管理、练习、错题本、排版预览和设置持久化均可直接体验；如需连接真实大模型 API 与本地 SQLite，请使用 \`pnpm run tauri:dev:lite\` 或 \`pnpm run tauri:dev\`。`,
        };
      }
      case 'ai_proxy_stream': {
        emitToChannel(args.onEvent, {
          type: 'error',
          message: '浏览器预览模式未启用 Rust 密钥安全流式代理，请使用桌面端体验真实 AI 流式对话。',
        });
        return null;
      }
      case 'ai_proxy_abort':
        return true;
      case 'ai_grade_answer': {
        const input = args.input as AiGradeAnswerInput;
        const normalizedUser = input.userAnswer.trim().toLowerCase();
        const normalizedRef = input.referenceAnswer.trim().toLowerCase();
        const isCorrect =
          Boolean(normalizedUser) &&
          (normalizedUser === normalizedRef || normalizedRef.includes(normalizedUser));
        const graded: AiGradeAnswerResult = {
          isCorrect,
          score: isCorrect ? 100 : 60,
          feedback: isCorrect
            ? '【浏览器预览模式】答案与参考要点高度吻合。'
            : `【浏览器预览模式】已记录作答，建议对照参考答案：${input.referenceAnswer}`,
        };
        return graded;
      }
      case 'ai_parse_questions':
      case 'ai_parse_questions_from_images':
        return {
          questions: [
            {
              type: 'single',
              content: '【浏览器预览模拟解析】以下哪种数据结构遵循后进先出（LIFO）原则？',
              options: [
                { id: 'A', text: '队列（Queue）' },
                { id: 'B', text: '栈（Stack）' },
                { id: 'C', text: '链表（Linked List）' },
                { id: 'D', text: '哈希表（Hash Map）' },
              ],
              answer: 'B',
              analysis: '栈只允许在一端进行压栈和出栈，因此符合 LIFO 原则。',
            },
          ],
          chunkErrors: [],
        };
      case 'ai_tool_get_questions_by_ids': {
        const ids = new Set(Array.isArray(args.ids) ? (args.ids as number[]).map(Number) : []);
        return activeQuestions()
          .filter((q) => ids.has(q.id))
          .map((q) => ({
            id: q.id,
            bankId: q.bankId,
            bankName: state.banks.find((b) => b.id === q.bankId)?.name ?? '示例题库',
            type: q.type,
            content: q.content,
            options: [],
            answer: q.answer,
            analysis: q.analysis,
            hasAnalysis: Boolean(q.analysis?.trim()),
          }));
      }
      case 'ai_tool_search_questions':
        return {
          query: String(args.query ?? ''),
          engine: 'browser-preview-mock',
          totalReturned: 0,
          items: [],
        };
      case 'ai_tool_list_bank_questions':
        return { page: 1, pageSize: 15, total: 0, hasMore: false, items: [] };
      case 'ai_tool_get_bank_outline': {
        const bankId = Number(args.bankId);
        const bank = state.banks.find((b) => b.id === bankId);
        const list = activeQuestions(bankId);
        return {
          bankId,
          bankName: bank?.name ?? '示例题库',
          page: 1,
          pageSize: 100,
          total: list.length,
          totalPages: list.length ? 1 : 0,
          hasMore: false,
          items: list.map((q) => ({
            id: q.id,
            type: q.type,
            stem: q.content,
            hasAnalysis: Boolean(q.analysis?.trim()),
          })),
        };
      }
      case 'ai_tool_get_wrong_book_and_weakness':
        return {
          totalWrongCount: state.wrongEntries.length,
          dueReviewCount: Object.keys(state.reviewStates).length,
          wrongItems: [],
          weakKnowledgePoints: [],
        };
      case 'typeset_preview_bank': {
        const options = args.options as TypesetExportOptions;
        const bank = state.banks.find((b) => b.id === options.bankId);
        let list = activeQuestions(options.bankId).map(stripDeletedAt);
        if (options.questionIds?.length) {
          const allowed = new Set(options.questionIds);
          list = list.filter((q) => allowed.has(q.id));
        }
        return buildTypesetPreview(bank?.name ?? '示例试卷', list, options);
      }
      case 'typeset_export_bank':
      case 'csv_download_template':
      case 'csv_export':
      case 'anki_export_apkg':
        return {
          success: false,
          cancelled: true,
          filePath: null,
          count: 0,
        };
      case 'csv_select_file':
      case 'toml_select_file':
      case 'ingest_select_file':
        return null;
      case 'csv_parse_file':
      case 'toml_parse_file':
        return { valid: [], errors: [], totalRows: 0 };
      case 'ingest_parse_file':
        return { sourceFormat: 'docx', questions: [], errors: [] };
      case 'document_extract_file':
      case 'document_extract_bytes':
        return {
          format: 'txt',
          text: '',
          summary: '浏览器预览模式暂不执行原生文档抽取',
          pageCount: null,
          sheetCount: null,
          images: [],
          warnings: ['如需本地 PDF/DOCX/XLSX 解析，请使用 Tauri 桌面端'],
        };
      case 'read_text_file':
      case 'read_image_data_url':
      case 'get_file_icon':
        return '';
      case 'db_health_status':
        return {
          ok: true,
          integrityMessages: ['browser-dev-runtime (localStorage)'],
          migratedFromV1: false,
          backupPath: null,
        };
      case 'db_list_changes_since':
        return [];
      case 'db_subscribe_changes':
        return null;
      case 'db_create_snapshot':
        return { success: true, path: '(browser-preview)/snapshot.json' };
      case 'migration_get_legacy_status':
        return {
          targetPath: '(browser-preview)/localStorage',
          targetExists: true,
          targetHasUserData: true,
          candidates: [],
          recommendedAction: 'none',
        };
      case 'migration_backup_and_replace_from_legacy':
        return {
          success: false,
          backupPath: null,
          sourcePath: '',
          targetPath: '',
        };
      case 'semantic_model_get_status':
      case 'semantic_model_delete':
        return state.semanticModel;
      case 'semantic_model_abort_download':
        return true;
      case 'semantic_model_set_backend': {
        state.semanticModel = {
          ...state.semanticModel,
          activeBackend: 'ngram',
        };
        return state.semanticModel;
      }
      case 'semantic_model_download': {
        emitToChannel(args.onEvent, {
          type: 'error',
          message: '浏览器预览模式不支持下载本地 BERT 权重，请在 Tauri 完整模式中使用。',
        });
        return state.semanticModel;
      }
      case 'mcp_get_status':
        return state.mcpStatus;
      case 'mcp_start': {
        state.mcpStatus = {
          ...state.mcpStatus,
          running: true,
          port: Number(args.port ?? state.mcpStatus.port),
        };
        persist();
        return state.mcpStatus;
      }
      case 'mcp_stop': {
        state.mcpStatus = { ...state.mcpStatus, running: false };
        persist();
        return state.mcpStatus;
      }
      case 'mcp_rotate_token': {
        state.mcpStatus = {
          ...state.mcpStatus,
          token: `qp_preview_${Math.random().toString(16).slice(2, 14)}`,
        };
        persist();
        return state.mcpStatus;
      }
      case 'app_check_update':
        return {
          hasUpdate: false,
          currentVersion: '2.0.0-beta.3 (browser-preview)',
          latestVersion: '2.0.0-beta.3',
          releaseName: 'v2.0.0-beta.3',
          releaseNotes: '',
          publishedAt: null,
          htmlUrl: 'https://github.com/Congmoow/QuestPilot/releases',
          assetName: null,
          assetUrl: null,
          assetSize: null,
          canDirectInstall: false,
        };
      case 'app_download_and_install_update':
        return {
          launched: false,
          willExit: false,
          installerPath: '',
          message: '浏览器预览模式不支持应用内安装更新',
        };
      case 'app_open_release_page':
        return null;
      case 'media_save_image_base64': {
        const raw = String(args.base64Data ?? '').trim();
        const dataUrl = raw.startsWith('data:image/')
          ? raw
          : `data:image/png;base64,${raw || 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNgAAAAAgAB4iG8MwAAAABJRU5ErkJggg=='}`;
        const mimeMatch = dataUrl.match(/^data:(image\/[a-zA-Z0-9.+-]+);base64,/);
        const mimeType = mimeMatch?.[1] || 'image/png';
        const ext =
          mimeType === 'image/jpeg'
            ? 'jpg'
            : mimeType === 'image/webp'
              ? 'webp'
              : mimeType === 'image/gif'
                ? 'gif'
                : mimeType === 'image/bmp'
                  ? 'bmp'
                  : 'png';
        const filename = `${computeDeterministicHex64(dataUrl)}.${ext}`;
        registerMockQuestionMedia(filename, dataUrl);
        return {
          filename,
          uri: `qp-media://${filename}`,
          mimeType,
          size: Math.max(64, Math.floor((dataUrl.length * 3) / 4)),
        };
      }
      case 'web_collector_open': {
        const targetUrl = String(args.url || 'https://i.chaoxing.com');
        const lower = targetUrl.toLowerCase();
        const isChaoxing = lower.includes('chaoxing.com');
        const isPta = lower.includes('pintia.cn');
        return {
          open: true,
          url: targetUrl,
          title: isChaoxing
            ? '超星学习通 · 计算机视觉作业（模拟预览）'
            : isPta
              ? 'PTA · 题集列表（模拟预览）'
              : '网页采集（模拟预览）',
          loading: false,
          detectedSite: isChaoxing ? 'chaoxing' : isPta ? 'pta' : 'generic',
        };
      }
      case 'web_collector_navigate': {
        const targetUrl = String(args.url || 'https://i.chaoxing.com');
        const lower = targetUrl.toLowerCase();
        const isChaoxing = lower.includes('chaoxing.com');
        const isPta = lower.includes('pintia.cn');
        return {
          open: true,
          url: targetUrl,
          title: isChaoxing
            ? '超星学习通 · 已批阅作业详情（模拟）'
            : isPta
              ? 'PTA · 题集详情（模拟）'
              : targetUrl,
          loading: false,
          detectedSite: isChaoxing ? 'chaoxing' : isPta ? 'pta' : 'generic',
        };
      }
      case 'web_collector_list_pta_problem_sets':
        return [
          {
            id: '1000000000000000001',
            name: '数据结构与算法基础题集（模拟）',
            problemSetType: 'EXERCISE',
            status: 'ACTIVE',
          },
        ];
      case 'web_collector_nav_action':
        return {
          open: true,
          url: 'https://mooc1.chaoxing.com/mooc2/work/view',
          title: '超星学习通 · 已批阅作业详情（模拟）',
          loading: false,
          detectedSite: 'chaoxing',
        };
      case 'web_collector_extract': {
        registerMockQuestionMedia(MOCK_CHAOXING_SAMPLE_IMG_FILENAME, MOCK_TINY_PNG_DATA_URL);
        const sampleUri = `qp-media://${MOCK_CHAOXING_SAMPLE_IMG_FILENAME}`;
        return {
          url: 'https://mooc1.chaoxing.com/mooc2/work/view',
          title: '计算机视觉 · 第三章图像滤波作业（模拟）',
          detectedSite: 'chaoxing',
          strategy: 'chaoxing_v2',
          questions: [
            {
              type: 'single',
              content: `如图所示滤波器中，哪种能在去噪的同时较好保持边缘信息？\n![滤波对比图](${sampleUri})`,
              options: [
                { id: 'A', text: '均值滤波' },
                { id: 'B', text: '双边滤波' },
                { id: 'C', text: '方框滤波' },
              ],
              answer: 'B',
              analysis: '双边滤波同时考虑空间距离权重与灰度差权重，跨边缘处权重小故能保边。',
              answerUncertain: false,
              imageCount: 1,
            },
            {
              type: 'boolean',
              content: 'Canny 边缘检测算法使用双阈值滞后连接以抑制孤立弱边缘。',
              options: [],
              answer: '正确',
              analysis: '高低双阈值配合非极大值抑制是 Canny 算法核心步骤。',
              answerUncertain: false,
              imageCount: 0,
            },
          ],
          rawPageText:
            '1. 哪种滤波器能在去噪的同时较好保持边缘信息？A. 均值滤波 B. 双边滤波 C. 方框滤波 正确答案：B',
          warnings: [],
          hasFontObfuscation: false,
          crossOriginFrameUrls: [],
          localizedImageCount: 1,
          failedImageCount: 0,
        };
      }
      case 'web_collector_clear_session':
      case 'web_collector_close':
        return { success: true };
      default:
        console.warn(`[QuestPilot Browser Preview] 未处理的 Tauri 命令: ${cmd}`, args);
        return null;
    }
  };

  return {
    invoke,
    transformCallback: (callback?: (payload: unknown) => void, once = false) => {
      const id = nextCallbackId++;
      if (typeof callback === 'function') {
        callbacks.set(id, { fn: callback, once });
      }
      return id;
    },
    unregisterCallback: (id: number) => {
      callbacks.delete(id);
    },
    unregisterEventListener: (_event: string, eventId: number) => {
      eventListeners.delete(eventId);
    },
    reset: () => {
      state = createInitialState();
      if (storage) {
        storage.removeItem(BROWSER_DEV_STORAGE_KEY);
      }
      persist();
    },
    getState: () => state,
  };
}

/**
 * 仅在纯浏览器开发预览（`pnpm run dev` 且无原生 Tauri 外壳）时挂载本地持久化 Tauri IPC 垫片。
 * 生产构建（`vite build` / `tauri build`）与真实 Tauri 窗口均不会触发此逻辑。
 */
export function installBrowserDevRuntime(): boolean {
  if (typeof window === 'undefined') return false;
  const browserWindow = window as unknown as Record<string, unknown>;
  if (browserWindow.__TAURI_INTERNALS__) return false;

  const bridge = createBrowserDevBridge(window.localStorage);

  browserWindow.__TAURI_INTERNALS__ = {
    invoke: bridge.invoke,
    transformCallback: bridge.transformCallback,
    unregisterCallback: bridge.unregisterCallback,
    metadata: {
      currentWindow: { label: 'main' },
      currentWebview: { windowLabel: 'main', label: 'main' },
    },
  };

  browserWindow.__TAURI_EVENT_PLUGIN_INTERNALS__ = {
    unregisterListener: bridge.unregisterEventListener,
  };

  const controller: BrowserDevController = {
    active: true,
    mode: 'mock',
    reset: bridge.reset,
    getState: bridge.getState,
  };
  browserWindow.__QUESTPILOT_BROWSER_DEV__ = controller;

  console.info(
    '[QuestPilot] 已启用浏览器开发预览模式（localStorage 持久化示例数据）。可在控制台调用 window.__QUESTPILOT_BROWSER_DEV__.reset() 重置示例数据。',
  );
  return true;
}
