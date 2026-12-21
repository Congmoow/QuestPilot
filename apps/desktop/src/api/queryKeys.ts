import type { QuestionType } from './types';

export const queryKeys = {
  questionBanks: {
    all: () => ['questionBanks'] as const,
    byId: (id: number) => ['questionBanks', id] as const,
  },
  questions: {
    all: () => ['questions'] as const,
    byBank: (bankId: number) => ['questions', bankId] as const,
    list: (bankId: number, page: number, pageSize: number, filterType: QuestionType | null) =>
      ['questions', bankId, 'list', page, pageSize, filterType] as const,
    search: (
      bankId: number,
      keyword: string,
      page: number,
      pageSize: number,
      filterType: QuestionType | null,
    ) => ['questions', bankId, 'search', keyword, page, pageSize, filterType] as const,
    trash: (bankId: number | null) => ['questions', 'trash', bankId] as const,
  },
  dashboard: {
    all: () => ['dashboard'] as const,
    stats: () => ['dashboard', 'stats'] as const,
    operationLogs: (limit: number) => ['dashboard', 'operationLogs', limit] as const,
    typeDistribution: (bankId: number | null) => ['dashboard', 'typeDistribution', bankId] as const,
    practiceStats: () => ['dashboard', 'practiceStats'] as const,
    practiceRecords: (bankId: number | null) => ['dashboard', 'practiceRecords', bankId] as const,
    activityHeatmap: (days: number) => ['dashboard', 'activityHeatmap', days] as const,
    reviewForecast: (bankId: number | null, days: number) =>
      ['dashboard', 'reviewForecast', bankId, days] as const,
    knowledgeMastery: (bankId: number | null) => ['dashboard', 'knowledgeMastery', bankId] as const,
  },
  review: {
    all: () => ['review'] as const,
    dueQueue: (bankId: number | null) => ['review', 'dueQueue', bankId] as const,
  },
  knowledge: {
    all: () => ['knowledge'] as const,
    list: (bankId: number) => ['knowledge', 'list', bankId] as const,
    questionLinks: (bankId: number) => ['knowledge', 'questionLinks', bankId] as const,
    overview: (bankId: number) => ['knowledge', 'overview', bankId] as const,
  },
  mcp: {
    status: () => ['mcp', 'status'] as const,
  },
  semantic: {
    modelStatus: () => ['semantic', 'modelStatus'] as const,
  },
  wrongBook: {
    all: () => ['wrongBook'] as const,
    items: (bankId: number | null, page: number, pageSize: number) =>
      ['wrongBook', 'items', bankId, page, pageSize] as const,
    counts: () => ['wrongBook', 'counts'] as const,
  },
  prompts: {
    all: () => ['prompts'] as const,
  },
  chatHistory: {
    all: (limit?: number) =>
      limit === undefined ? (['chatHistory'] as const) : (['chatHistory', limit] as const),
  },
  settings: {
    all: () => ['settings'] as const,
    wrongBookThreshold: () => ['settings', 'wrongBookThreshold'] as const,
    autoKnowledgeAiEnabled: () => ['settings', 'autoKnowledgeAiEnabled'] as const,
    apiConfig: () => ['settings', 'apiConfig'] as const,
    apiProfiles: () => ['settings', 'apiProfiles'] as const,
  },
  app: {
    updateCheck: () => ['app', 'updateCheck'] as const,
  },
} as const;
