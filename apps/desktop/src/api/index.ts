/**
 * 前端 API 调用层
 * 所有桌面命令与实时事件均由 Rust `tauri-specta` 生成的 `@questpilot/bindings` 强类型契约驱动。
 */

import { Channel } from '@tauri-apps/api/core';
import {
  commands,
  events,
  type CreateQuestionInput as BindingCreateQuestionInput,
  type DbChangedBatch,
  type Value as JsonValue,
} from '@questpilot/bindings';
import { getDesktopRuntime } from '../lib/desktopRuntime';
import { normalizeFileSelectionResult, normalizeSaveDialogResult } from './runtimeAdapters';
import {
  AiParseResultSchema,
  ApiConfigSchema,
  QuestionBankSchema,
  safeValidate,
  strictValidate,
} from './schemas';
import type {
  AiChatResult,
  AiMessage,
  AiParseResult,
  ApiConfig,
  ApiConnectionResult,
  ChangeEvent,
  ChatHistory,
  CreateQuestionBankInput,
  CreateQuestionInput,
  DashboardStats,
  DbHealthStatus,
  DedupResult,
  DraftData,
  FileSelectionResult,
  ImportResult,
  LegacyDatabaseReplaceResult,
  LegacyDatabaseStatus,
  LocaleCode,
  OperationLog,
  PaginatedResult,
  ParseResult,
  PracticeRecord,
  PracticeRecordInput,
  PracticeStats,
  Prompt,
  QueryOptions,
  Question,
  QuestionBank,
  QuestionRevision,
  SaveDialogResult,
  SnapshotResult,
  SuccessResult,
  ThemeType,
  WrongBookCount,
  WrongBookItem,
  WrongBookPracticeResult,
} from './types';

export type {
  AiChatResult,
  AiMessage,
  AiParseResult,
  ApiConfig,
  ApiConnectionResult,
  AppError,
  ChangeEvent,
  ChatHistory,
  CreatePromptInput,
  CreateQuestionBankInput,
  CreateQuestionInput,
  DashboardStats,
  DbChangedBatch,
  DbHealthStatus,
  DedupResult,
  DuplicateGroup,
  DraftData,
  ErrorCode,
  FileSelectionResult,
  ImportResult,
  LegacyDatabaseCandidate,
  LegacyDatabaseReplaceResult,
  LegacyDatabaseStatus,
  LocaleCode,
  OperationLog,
  PaginatedResult,
  ParseError,
  ParseResult,
  PracticeRecord,
  PracticeRecordInput,
  PracticeStats,
  Prompt,
  QueryOptions,
  Question,
  QuestionBank,
  QuestionKind,
  QuestionOption,
  QuestionRecord,
  QuestionRevision,
  QuestionType,
  ReviewCardState,
  ReviewState,
  SaveDialogResult,
  SnapshotResult,
  SuccessResult,
  ThemeType,
  WrongBookCount,
  WrongBookItem,
  WrongBookPracticeResult,
} from './types';

const normalizeBank = (bank: QuestionBank): QuestionBank => ({
  ...bank,
  questionCount: bank.questionCount ?? bank.question_count ?? 0,
});

const toBindingQuestionInput = (data: CreateQuestionInput): BindingCreateQuestionInput => {
  const { bankId: _bankId, ...payload } = data;
  return payload as BindingCreateQuestionInput;
};

// ==================== 题库 API ====================

export const createQuestionBank = async (data: CreateQuestionBankInput): Promise<QuestionBank> => {
  return commands.questionBankCreate(data);
};

export const getAllQuestionBanks = async (): Promise<QuestionBank[]> => {
  const banks = await commands.questionBankGetAll();
  return banks
    .map(normalizeBank)
    .map((b) => safeValidate(QuestionBankSchema, b, 'getAllQuestionBanks'));
};

export const getQuestionBankById = async (id: number): Promise<QuestionBank | null> => {
  return commands.questionBankGetById(id);
};

export const updateQuestionBank = async (
  id: number,
  data: CreateQuestionBankInput,
): Promise<QuestionBank | null> => {
  return commands.questionBankUpdate(id, data);
};

export const deleteQuestionBank = async (id: number): Promise<void> => {
  await commands.questionBankDelete(id);
};

// ==================== 题目 API ====================

export const createQuestion = async (data: CreateQuestionInput): Promise<Question> => {
  const { bankId } = data;
  return (await commands.questionCreate(
    toBindingQuestionInput(data),
    bankId as number,
  )) as unknown as Question;
};

export const createQuestionsBatch = async (
  bankId: number,
  questions: CreateQuestionInput[],
): Promise<ImportResult> => {
  return commands.questionCreateBatch(bankId, questions.map(toBindingQuestionInput));
};

export const getQuestionsByBankId = async (
  bankId: number,
  options: QueryOptions = {},
): Promise<PaginatedResult<Question>> => {
  return (await commands.questionGetByBankId(
    bankId,
    options.page ?? null,
    options.pageSize ?? null,
    options.type ?? null,
  )) as unknown as PaginatedResult<Question>;
};

export const getRandomQuestions = async (
  bankId: number,
  options: Pick<QueryOptions, 'type'> & { limit?: number } = {},
): Promise<Question[]> => {
  return (await commands.questionGetRandom(
    bankId,
    options.limit ?? null,
    options.type ?? null,
  )) as unknown as Question[];
};

export const getQuestionById = async (id: number): Promise<Question | null> => {
  return (await commands.questionGetById(id)) as unknown as Question | null;
};

export const updateQuestion = async (
  id: number,
  data: Partial<CreateQuestionInput>,
): Promise<Question | null> => {
  return (await commands.questionUpdate(
    id,
    toBindingQuestionInput(data as CreateQuestionInput),
  )) as unknown as Question | null;
};

export const deleteQuestions = async (ids: number[]): Promise<void> => {
  await commands.questionDelete(ids);
};

export const restoreQuestions = async (ids: number[]): Promise<number> => {
  return commands.questionRestore(ids);
};

export const listTrashQuestions = async (bankId?: number | null): Promise<Question[]> => {
  return (await commands.questionListTrash(bankId ?? null)) as unknown as Question[];
};

export const listQuestionRevisions = async (questionId: number): Promise<QuestionRevision[]> => {
  return commands.questionListRevisions(questionId);
};

export const searchQuestions = async (
  bankId: number,
  keyword: string,
  options: QueryOptions = {},
): Promise<PaginatedResult<Question>> => {
  return (await commands.questionSearch(
    bankId,
    keyword,
    options.page ?? null,
    options.pageSize ?? null,
    options.type ?? null,
  )) as unknown as PaginatedResult<Question>;
};

// ==================== CSV / TOML / 文件 API ====================

export const downloadCsvTemplate = async (): Promise<SaveDialogResult> => {
  return normalizeSaveDialogResult(await commands.csvDownloadTemplate());
};

export const selectCsvFile = async (): Promise<FileSelectionResult> => {
  return normalizeFileSelectionResult(await commands.csvSelectFile());
};

export const parseCsvFile = async (filePath: string): Promise<ParseResult> => {
  return (await commands.csvParseFile(filePath)) as unknown as ParseResult;
};

export const selectTomlFile = async (): Promise<FileSelectionResult> => {
  return normalizeFileSelectionResult(await commands.tomlSelectFile());
};

export const parseTomlFile = async (filePath: string): Promise<ParseResult> => {
  return (await commands.tomlParseFile(filePath)) as unknown as ParseResult;
};

export const getFileIcon = async (filePath: string): Promise<string> => {
  return commands.getFileIcon(filePath);
};

export const readTextFile = async (filePath: string): Promise<string> => {
  return commands.readTextFile(filePath);
};

export const importQuestions = async (
  bankId: number,
  questions: CreateQuestionInput[],
): Promise<ImportResult> => {
  return commands.csvImport(bankId, questions.map(toBindingQuestionInput));
};

export const exportQuestionBank = async (bankId: number): Promise<SaveDialogResult> => {
  return normalizeSaveDialogResult(await commands.csvExport(bankId));
};

// ==================== 统计与数据库维护 / 实时变更流 API ====================

export const getDashboardStats = async (): Promise<DashboardStats> => {
  return (await commands.statsGetDashboard()) as unknown as DashboardStats;
};

export const getOperationLogs = async (limit = 10): Promise<OperationLog[]> => {
  return commands.statsGetOperationLogs(limit);
};

export const getTypeDistribution = async (
  bankId: number | null = null,
): Promise<Array<{ type: string; count: number }>> => {
  return commands.statsGetTypeDistribution(bankId);
};

export const getDbHealthStatus = async (): Promise<DbHealthStatus> => {
  return commands.dbHealthStatus();
};

export const listDbChangesSince = async (
  sinceSeq: number,
  limit?: number | null,
): Promise<ChangeEvent[]> => {
  return commands.dbListChangesSince(sinceSeq, limit ?? null);
};

export const subscribeDbChanges = async (
  onBatch: (batch: DbChangedBatch) => void,
  sinceSeq?: number | null,
): Promise<Channel<DbChangedBatch>> => {
  const channel = new Channel<DbChangedBatch>();
  channel.onmessage = onBatch;
  await commands.dbSubscribeChanges(sinceSeq ?? null, channel);
  return channel;
};

export const listenDbChangedEvent = async (
  handler: (batch: DbChangedBatch) => void,
): Promise<() => void> => {
  return events.dbChangedEvent.listen((event) => handler(event.payload));
};

export const createDbSnapshot = async (targetPath: string): Promise<SnapshotResult> => {
  return commands.dbCreateSnapshot(targetPath);
};

// ==================== 设置 API ====================

export const getTheme = async (): Promise<ThemeType> => {
  return (await commands.settingsGetTheme()) as ThemeType;
};

export const setTheme = async (theme: ThemeType): Promise<void> => {
  await commands.settingsSetTheme(theme);
};

export const getLocale = async (): Promise<LocaleCode> => {
  return (await commands.settingsGetLocale()) as LocaleCode;
};

export const setLocale = async (locale: LocaleCode): Promise<void> => {
  await commands.settingsSetLocale(locale);
};

export const getWrongBookThreshold = async (): Promise<number> => {
  return commands.settingsGetWrongBookThreshold();
};

export const setWrongBookThreshold = async (threshold: number): Promise<void> => {
  await commands.settingsSetWrongBookThreshold(threshold);
};

// ==================== 草稿 API ====================

export const saveDraft = async (data: DraftData): Promise<SuccessResult> => {
  return commands.draftSave(data as unknown as JsonValue);
};

export const loadDraft = async (): Promise<DraftData | null> => {
  return (await commands.draftLoad()) as unknown as DraftData | null;
};

export const clearDraft = async (): Promise<SuccessResult> => {
  return commands.draftClear();
};

// ==================== 设置扩展 API ====================

export const getApiConfig = async (): Promise<ApiConfig> => {
  const raw = await commands.settingsGetApiConfig();
  return safeValidate(ApiConfigSchema, raw, 'getApiConfig');
};

export const setApiConfig = async (
  config: Pick<ApiConfig, 'apiKey' | 'apiUrl' | 'modelId' | 'provider'>,
): Promise<SuccessResult> => {
  return commands.settingsSetApiConfig(config);
};

export const testApiConnection = async (
  config?: Partial<Pick<ApiConfig, 'apiKey' | 'apiUrl' | 'modelId' | 'provider'>>,
): Promise<ApiConnectionResult> => {
  return (await commands.settingsTestApiConnection(
    config ?? null,
  )) as unknown as ApiConnectionResult;
};

// ==================== 数据迁移 API ====================

export const getLegacyDatabaseStatus = async (): Promise<LegacyDatabaseStatus> => {
  return commands.migrationGetLegacyStatus();
};

export const getRuntimeName = (): 'tauri' => getDesktopRuntime();

export const backupAndReplaceFromLegacy = async (
  legacyPath: string,
): Promise<LegacyDatabaseReplaceResult> => {
  return commands.migrationBackupAndReplaceFromLegacy(legacyPath, 'BACKUP_AND_REPLACE');
};

// ==================== 查重 API ====================

export const findDuplicates = async (bankId: number): Promise<DedupResult> => {
  return commands.questionFindDuplicates(bankId);
};

// ==================== AI API ====================

export const parseQuestionsWithAI = async (content: string): Promise<AiParseResult> => {
  const raw = await commands.aiParseQuestions(content);
  return strictValidate(AiParseResultSchema, raw, 'AI 解析题目');
};

export const chatWithAI = async (
  messages: AiMessage[],
  promptId?: number | null,
): Promise<AiChatResult> => {
  return (await commands.aiChat(messages, promptId ?? null)) as unknown as AiChatResult;
};

// ==================== Prompt API ====================

export const getAllPrompts = async (): Promise<Prompt[]> => commands.promptGetAll();

export const getPromptById = async (id: number): Promise<Prompt | null> =>
  commands.promptGetById(id);

export const createPrompt = async (data: { name: string; content: string }): Promise<Prompt> => {
  return commands.promptCreate(data);
};

export const updatePrompt = async (
  id: number,
  data: { name: string; content: string },
): Promise<Prompt | null> => {
  return commands.promptUpdate(id, data);
};

export const deletePrompt = async (id: number): Promise<SuccessResult> => commands.promptDelete(id);

// ==================== 聊天历史 API ====================

export const saveChatHistory = async (data: {
  title?: string | null;
  messages: unknown;
  promptId?: number | null;
}): Promise<ChatHistory> => {
  return commands.chatHistorySave({
    title: data.title ?? null,
    messages: data.messages as JsonValue,
    promptId: data.promptId ?? null,
  });
};

export const updateChatHistory = async (
  id: number,
  messages: unknown,
): Promise<ChatHistory | null> => {
  return commands.chatHistoryUpdate(id, messages as JsonValue);
};

export const getAllChatHistory = async (limit = 50): Promise<ChatHistory[]> => {
  return commands.chatHistoryGetAll(limit);
};

export const getChatHistoryById = async (id: number): Promise<ChatHistory | null> => {
  return commands.chatHistoryGetById(id);
};

export const deleteChatHistory = async (id: number): Promise<SuccessResult> => {
  return commands.chatHistoryDelete(id);
};

// ==================== 练习 API ====================

export const savePracticeRecord = async (record: PracticeRecordInput): Promise<SuccessResult> => {
  return commands.practiceSaveRecord(record);
};

export const getPracticeRecords = async (bankId: number, limit = 20): Promise<PracticeRecord[]> => {
  return commands.practiceGetRecords(bankId, limit);
};

export const getAllPracticeStats = async (): Promise<PracticeStats[]> =>
  commands.practiceGetAllStats();

// ==================== 错题本 API ====================

export const getWrongBookCountsByBank = async (): Promise<WrongBookCount[]> => {
  return commands.wrongBookGetCountsByBank();
};

export const getWrongBookItems = async (
  bankId?: number | null,
  options: Pick<QueryOptions, 'page' | 'pageSize'> = {},
): Promise<PaginatedResult<WrongBookItem>> => {
  return (await commands.wrongBookGetItems(
    bankId ?? null,
    options.page ?? null,
    options.pageSize ?? null,
  )) as unknown as PaginatedResult<WrongBookItem>;
};

export const getRandomWrongBookQuestions = async (
  bankId?: number | null,
  limit = 20,
): Promise<Question[]> => {
  return (await commands.wrongBookGetRandomQuestions(
    bankId ?? null,
    limit,
  )) as unknown as Question[];
};

export const updateWrongBookFromPractice = async (
  results: WrongBookPracticeResult[],
  threshold?: number,
): Promise<SuccessResult> => {
  return commands.wrongBookUpdateFromPractice(results, threshold ?? null);
};

export const removeWrongBookItem = async (questionId: number): Promise<SuccessResult> => {
  return commands.wrongBookRemoveItem(questionId);
};

export const clearWrongBook = async (bankId?: number | null): Promise<SuccessResult> => {
  return commands.wrongBookClear(bankId ?? null);
};

// ==================== 默认导出 ====================

export default {
  questionBank: {
    create: createQuestionBank,
    getAll: getAllQuestionBanks,
    getById: getQuestionBankById,
    update: updateQuestionBank,
    delete: deleteQuestionBank,
  },
  question: {
    create: createQuestion,
    createBatch: createQuestionsBatch,
    getByBankId: getQuestionsByBankId,
    getRandom: getRandomQuestions,
    getById: getQuestionById,
    update: updateQuestion,
    delete: deleteQuestions,
    restore: restoreQuestions,
    listTrash: listTrashQuestions,
    listRevisions: listQuestionRevisions,
    search: searchQuestions,
  },
  csv: {
    downloadTemplate: downloadCsvTemplate,
    selectFile: selectCsvFile,
    parseFile: parseCsvFile,
    import: importQuestions,
    export: exportQuestionBank,
  },
  toml: {
    selectFile: selectTomlFile,
    parseFile: parseTomlFile,
  },
  icon: {
    getFileIcon,
  },
  file: {
    readText: readTextFile,
  },
  stats: {
    getDashboard: getDashboardStats,
    getOperationLogs,
    getTypeDistribution,
  },
  db: {
    healthStatus: getDbHealthStatus,
    listChangesSince: listDbChangesSince,
    subscribeChanges: subscribeDbChanges,
    listenChangedEvent: listenDbChangedEvent,
    createSnapshot: createDbSnapshot,
  },
  settings: {
    getTheme,
    setTheme,
    getLocale,
    setLocale,
    getApiConfig,
    setApiConfig,
    testApiConnection,
    getWrongBookThreshold,
    setWrongBookThreshold,
  },
  migration: {
    getRuntimeName,
    getLegacyStatus: getLegacyDatabaseStatus,
    backupAndReplaceFromLegacy,
  },
  draft: {
    save: saveDraft,
    load: loadDraft,
    clear: clearDraft,
  },
  ai: {
    parseQuestions: parseQuestionsWithAI,
    chat: chatWithAI,
  },
  prompt: {
    getAll: getAllPrompts,
    getById: getPromptById,
    create: createPrompt,
    update: updatePrompt,
    delete: deletePrompt,
  },
  chatHistory: {
    save: saveChatHistory,
    update: updateChatHistory,
    getAll: getAllChatHistory,
    getById: getChatHistoryById,
    delete: deleteChatHistory,
  },
  practice: {
    saveRecord: savePracticeRecord,
    getRecords: getPracticeRecords,
    getAllStats: getAllPracticeStats,
  },
  wrongBook: {
    getCountsByBank: getWrongBookCountsByBank,
    getItems: getWrongBookItems,
    getRandomQuestions: getRandomWrongBookQuestions,
    updateFromPractice: updateWrongBookFromPractice,
    removeItem: removeWrongBookItem,
    clear: clearWrongBook,
  },
};
