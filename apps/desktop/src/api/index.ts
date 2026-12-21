/**
 * 前端 API 调用层
 * 所有桌面命令与实时事件均由 Rust `tauri-specta` 生成的 `@questpilot/bindings` 强类型契约驱动。
 */

import { Channel } from '@tauri-apps/api/core';
import { z } from 'zod';
import {
  commands,
  events,
  type AiChatContextOptions,
  type AiGradeAnswerInput,
  type AiGradeAnswerResult,
  type AiImageInput,
  type CreateQuestionInput as BindingCreateQuestionInput,
  type DbChangedBatch,
  type PracticeFinishInput,
  type Value as JsonValue,
} from '@questpilot/bindings';
import { getDesktopRuntime } from '../lib/desktopRuntime';
import { normalizeFileSelectionResult, normalizeSaveDialogResult } from './runtimeAdapters';
import {
  AiChatResultSchema,
  AiParseResultSchema,
  ApiConfigSchema,
  ApiConnectionResultSchema,
  DashboardStatsSchema,
  DraftDataSchema,
  DueReviewItemSchema,
  PaginatedResultSchema,
  ParseResultSchema,
  QuestionBankSchema,
  QuestionSchema,
  SimilarQuestionSchema,
  WrongBookItemSchema,
  safeValidate,
  strictValidate,
} from './schemas';
import type {
  AiChatResult,
  AiMessage,
  AiParseResult,
  AiProxyStreamEvent,
  AiProxyStreamRequest,
  AiRuntimeTarget,
  AiToolBankOutlinePage,
  AiToolQuestionItem,
  AiToolQuestionPage,
  AiToolSearchResult,
  AiToolStudyDiagnosis,
  ApiConfig,
  ApiConnectionResult,
  AutoKnowledgeAssignment,
  AutoKnowledgeResult,
  BankKnowledgeOverview,
  ChangeEvent,
  ChatHistory,
  CreateQuestionBankInput,
  CreateQuestionInput,
  DailyActivityPoint,
  DashboardStats,
  DbHealthStatus,
  DedupResult,
  DocumentExtractResult,
  DraftData,
  DueReviewItem,
  FileSelectionResult,
  FsrsForecastDay,
  FsrsOptimizationResult,
  FsrsRating,
  FsrsReviewOutcome,
  ImportResult,
  IngestParseResult,
  KnowledgeMastery,
  KnowledgePoint,
  LegacyDatabaseReplaceResult,
  LegacyDatabaseStatus,
  LocaleCode,
  McpServerStatus,
  OperationLog,
  PaginatedResult,
  ParseResult,
  PracticeRecord,
  PracticeRecordInput,
  PracticeStats,
  PreparedAiChatContext,
  Prompt,
  PtaProblemSetSummary,
  PublicApiProfile,
  QueryOptions,
  Question,
  QuestionBank,
  QuestionKnowledgeLink,
  QuestionRevision,
  SaveApiProfileInput,
  SavedMediaAsset,
  SaveDialogResult,
  SemanticDedupResult,
  SemanticModelDownloadEvent,
  SemanticModelStatus,
  SimilarQuestion,
  SnapshotResult,
  SuccessResult,
  TestApiConfigInput,
  ThemeType,
  TypesetExportOptions,
  TypesetPreview,
  UpdateCheckResult,
  UpdateDownloadProgress,
  UpdateInstallResult,
  WebCollectorEvent,
  WebCollectorExtractPayload,
  WebCollectorNavAction,
  WebCollectorStatus,
  WrongBookCount,
  WrongBookItem,
  WrongBookPracticeResult,
} from './types';

export type {
  AutoKnowledgeAssignment,
  AutoKnowledgeResult,
  BankKnowledgeOverview,
  QuestionKnowledgeLink,
  WebCollectorRawOption,
  WebCollectorRawQuestion,
} from './types';

export type {
  AiChatContextOptions,
  AiChatResult,
  AiFileAttachment,
  AiGradeAnswerInput,
  AiGradeAnswerResult,
  AiImageInput,
  AiMessage,
  AiParseResult,
  AiProxyStreamEvent,
  AiProxyStreamRequest,
  AiRuntimeTarget,
  AiStudyContextSummary,
  ApiConfig,
  ApiConnectionResult,
  AppError,
  ChangeEvent,
  ChatHistory,
  CreatePromptInput,
  CreateQuestionBankInput,
  CreateQuestionInput,
  DailyActivityPoint,
  DashboardStats,
  DbChangedBatch,
  DbHealthStatus,
  DedupResult,
  DocumentExtractResult,
  DueReviewItem,
  DuplicateGroup,
  DraftData,
  ErrorCode,
  ExtractedDocumentImage,
  FileSelectionResult,
  FsrsForecastDay,
  FsrsOptimizationResult,
  FsrsRating,
  FsrsReviewOutcome,
  ImportResult,
  IngestParseResult,
  KnowledgeMastery,
  KnowledgePoint,
  LegacyDatabaseCandidate,
  LegacyDatabaseReplaceResult,
  LegacyDatabaseStatus,
  LocaleCode,
  McpServerStatus,
  OperationLog,
  PaginatedResult,
  ParseError,
  ParseResult,
  PracticeRecord,
  PracticeRecordInput,
  PracticeStats,
  PreparedAiChatContext,
  Prompt,
  PtaProblemSetSummary,
  PublicApiProfile,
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
  SaveApiProfileInput,
  SavedMediaAsset,
  SaveDialogResult,
  SemanticDedupResult,
  SemanticDuplicateGroup,
  SemanticModelDownloadEvent,
  SemanticModelStatus,
  SimilarQuestion,
  SnapshotResult,
  SuccessResult,
  TestApiConfigInput,
  ThemeType,
  TypesetAnswerMode,
  TypesetExportFormat,
  TypesetExportOptions,
  TypesetPreview,
  TypesetTemplate,
  UpdateCheckResult,
  UpdateDownloadProgress,
  UpdateInstallResult,
  WebCollectorEvent,
  WebCollectorExtractPayload,
  WebCollectorNavAction,
  WebCollectorStatus,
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

const QuestionListSchema = z.array(QuestionSchema);
const NullableQuestionSchema = QuestionSchema.nullable();
const PaginatedQuestionsSchema = PaginatedResultSchema(QuestionSchema);
const PaginatedWrongBookSchema = PaginatedResultSchema(WrongBookItemSchema);
const DueReviewListSchema = z.array(DueReviewItemSchema);
const SimilarQuestionListSchema = z.array(SimilarQuestionSchema);
const NullableDraftSchema = DraftDataSchema.nullable();

const toJsonValue = (data: DraftData): JsonValue => JSON.parse(JSON.stringify(data)) as JsonValue;

// ==================== 题目 API ====================

export const createQuestion = async (data: CreateQuestionInput): Promise<Question> => {
  const { bankId } = data;
  const raw = await commands.questionCreate(toBindingQuestionInput(data), bankId as number);
  return safeValidate(QuestionSchema, raw, 'createQuestion');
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
  const raw = await commands.questionGetByBankId(
    bankId,
    options.page ?? null,
    options.pageSize ?? null,
    options.type ?? null,
  );
  return safeValidate(PaginatedQuestionsSchema, raw, 'getQuestionsByBankId');
};

export const getRandomQuestions = async (
  bankId: number,
  options: Pick<QueryOptions, 'type'> & { limit?: number } = {},
): Promise<Question[]> => {
  const raw = await commands.questionGetRandom(bankId, options.limit ?? null, options.type ?? null);
  return safeValidate(QuestionListSchema, raw, 'getRandomQuestions');
};

export const getQuestionById = async (id: number): Promise<Question | null> => {
  const raw = await commands.questionGetById(id);
  return safeValidate(NullableQuestionSchema, raw, 'getQuestionById');
};

export const updateQuestion = async (
  id: number,
  data: CreateQuestionInput,
): Promise<Question | null> => {
  const raw = await commands.questionUpdate(id, toBindingQuestionInput(data));
  return safeValidate(NullableQuestionSchema, raw, 'updateQuestion');
};

export const deleteQuestions = async (ids: number[]): Promise<void> => {
  await commands.questionDelete(ids);
};

export const restoreQuestions = async (ids: number[]): Promise<number> => {
  return commands.questionRestore(ids);
};

export const listTrashQuestions = async (bankId?: number | null): Promise<Question[]> => {
  const raw = await commands.questionListTrash(bankId ?? null);
  return safeValidate(QuestionListSchema, raw, 'listTrashQuestions');
};

export const listQuestionRevisions = async (questionId: number): Promise<QuestionRevision[]> => {
  return commands.questionListRevisions(questionId);
};

export const searchQuestions = async (
  bankId: number,
  keyword: string,
  options: QueryOptions = {},
): Promise<PaginatedResult<Question>> => {
  const raw = await commands.questionSearch(
    bankId,
    keyword,
    options.page ?? null,
    options.pageSize ?? null,
    options.type ?? null,
  );
  return safeValidate(PaginatedQuestionsSchema, raw, 'searchQuestions');
};

// ==================== CSV / TOML / 文件 API ====================

export const downloadCsvTemplate = async (): Promise<SaveDialogResult> => {
  return normalizeSaveDialogResult(await commands.csvDownloadTemplate());
};

export const selectCsvFile = async (): Promise<FileSelectionResult> => {
  return normalizeFileSelectionResult(await commands.csvSelectFile());
};

export const parseCsvFile = async (filePath: string): Promise<ParseResult> => {
  const raw = await commands.csvParseFile(filePath);
  return safeValidate(ParseResultSchema, raw, 'parseCsvFile');
};

export const selectTomlFile = async (): Promise<FileSelectionResult> => {
  return normalizeFileSelectionResult(await commands.tomlSelectFile());
};

export const parseTomlFile = async (filePath: string): Promise<ParseResult> => {
  const raw = await commands.tomlParseFile(filePath);
  return safeValidate(ParseResultSchema, raw, 'parseTomlFile');
};

export const getFileIcon = async (filePath: string): Promise<string> => {
  return commands.getFileIcon(filePath);
};

export const readTextFile = async (filePath: string): Promise<string> => {
  return commands.readTextFile(filePath);
};

export const readImageDataUrl = async (filePath: string): Promise<string> => {
  return commands.readImageDataUrl(filePath);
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
  const raw = await commands.statsGetDashboard();
  return safeValidate(DashboardStatsSchema, raw, 'getDashboardStats');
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
  return commands.draftSave(toJsonValue(data));
};

export const loadDraft = async (): Promise<DraftData | null> => {
  const raw = await commands.draftLoad();
  return safeValidate(NullableDraftSchema, raw, 'loadDraft');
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

export const listApiProfiles = async (): Promise<PublicApiProfile[]> => {
  return commands.settingsListApiProfiles();
};

export const saveApiProfile = async (input: SaveApiProfileInput): Promise<PublicApiProfile> => {
  return commands.settingsSaveApiProfile(input);
};

export const activateApiProfile = async (profileId: string): Promise<ApiConfig> => {
  const raw = await commands.settingsActivateApiProfile(profileId);
  return safeValidate(ApiConfigSchema, raw, 'activateApiProfile');
};

export const deleteApiProfile = async (profileId: string): Promise<PublicApiProfile[]> => {
  return commands.settingsDeleteApiProfile(profileId);
};

export const testApiConnection = async (
  config?: TestApiConfigInput,
): Promise<ApiConnectionResult> => {
  const raw = await commands.settingsTestApiConnection(config ?? null);
  return safeValidate(ApiConnectionResultSchema, raw, 'testApiConnection');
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

export const parseQuestionsFromImagesWithAI = async (
  images: AiImageInput[],
  extraText?: string | null,
): Promise<AiParseResult> => {
  const raw = await commands.aiParseQuestionsFromImages(images, extraText ?? null);
  return strictValidate(AiParseResultSchema, raw, 'AI 图片 OCR 解析题目');
};

export const gradeAnswerWithAI = async (
  input: AiGradeAnswerInput,
): Promise<AiGradeAnswerResult> => {
  return commands.aiGradeAnswer(input);
};

export const chatWithAI = async (
  messages: AiMessage[],
  promptId?: number | null,
  contextOptions?: AiChatContextOptions | null,
): Promise<AiChatResult> => {
  const raw = await commands.aiChat(messages, promptId ?? null, contextOptions ?? null);
  return safeValidate(AiChatResultSchema, raw, 'chatWithAI');
};

export const getAiRuntimeTarget = async (): Promise<AiRuntimeTarget | null> => {
  return (await commands.aiGetRuntimeTarget()) ?? null;
};

export const prepareAiChatContext = async (
  messages: AiMessage[],
  promptId?: number | null,
  contextOptions?: AiChatContextOptions | null,
): Promise<PreparedAiChatContext | null> => {
  return (
    (await commands.aiPrepareChatContext(messages, promptId ?? null, contextOptions ?? null)) ??
    null
  );
};

export const streamAiProxy = async (
  request: AiProxyStreamRequest,
  onEvent: (event: AiProxyStreamEvent) => void,
): Promise<void> => {
  const channel = new Channel<AiProxyStreamEvent>();
  channel.onmessage = onEvent;
  await commands.aiProxyStream(request, channel);
};

export const abortAiProxyStream = async (requestId: string): Promise<boolean> => {
  return Boolean(await commands.aiProxyAbort(requestId));
};

export const getAiToolQuestionsByIds = async (ids: number[]): Promise<AiToolQuestionItem[]> => {
  return (await commands.aiToolGetQuestionsByIds(ids)) ?? [];
};

export const searchAiToolQuestions = async (
  query: string,
  bankId?: number | null,
  limit?: number | null,
): Promise<AiToolSearchResult> => {
  return await commands.aiToolSearchQuestions(query, bankId ?? null, limit ?? null);
};

export const listAiToolBankQuestions = async (params?: {
  bankId?: number | null;
  onlyWithoutAnalysis?: boolean | null;
  questionType?: string | null;
  page?: number | null;
  pageSize?: number | null;
}): Promise<AiToolQuestionPage> => {
  return await commands.aiToolListBankQuestions(
    params?.bankId ?? null,
    params?.onlyWithoutAnalysis ?? null,
    params?.questionType ?? null,
    params?.page ?? null,
    params?.pageSize ?? null,
  );
};

export const getAiToolBankOutline = async (params: {
  bankId: number;
  onlyWithoutAnalysis?: boolean | null;
  questionType?: string | null;
  page?: number | null;
  pageSize?: number | null;
}): Promise<AiToolBankOutlinePage> => {
  return await commands.aiToolGetBankOutline(
    params.bankId,
    params.onlyWithoutAnalysis ?? null,
    params.questionType ?? null,
    params.page ?? null,
    params.pageSize ?? null,
  );
};

export const getAiToolWrongBookAndWeakness = async (
  bankId?: number | null,
  limit?: number | null,
): Promise<AiToolStudyDiagnosis> => {
  return await commands.aiToolGetWrongBookAndWeakness(bankId ?? null, limit ?? null);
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

export const finishPracticeSession = async (input: PracticeFinishInput): Promise<SuccessResult> => {
  return commands.practiceFinishSession(input);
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
  const raw = await commands.wrongBookGetItems(
    bankId ?? null,
    options.page ?? null,
    options.pageSize ?? null,
  );
  return safeValidate(PaginatedWrongBookSchema, raw, 'getWrongBookItems');
};

export const getRandomWrongBookQuestions = async (
  bankId?: number | null,
  limit = 20,
): Promise<Question[]> => {
  const raw = await commands.wrongBookGetRandomQuestions(bankId ?? null, limit);
  return safeValidate(QuestionListSchema, raw, 'getRandomWrongBookQuestions');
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

// ==================== M6 FSRS-5 复习 / 知识点掌握度 / 语义向量 API ====================

export const getDueReviewQueue = async (
  bankId?: number | null,
  limit = 30,
): Promise<DueReviewItem[]> => {
  const raw = await commands.reviewGetDueQueue(bankId ?? null, limit);
  return safeValidate(DueReviewListSchema, raw, 'getDueReviewQueue');
};

export const submitReviewRating = async (
  questionId: number,
  rating: FsrsRating,
): Promise<FsrsReviewOutcome> => {
  return commands.reviewSubmitRating(questionId, rating);
};

export const getReviewForecast = async (
  bankId?: number | null,
  days = 14,
): Promise<FsrsForecastDay[]> => {
  return commands.reviewGetForecast(bankId ?? null, days);
};

export const optimizeFsrsParameters = async (): Promise<FsrsOptimizationResult> => {
  return commands.reviewOptimizeParameters();
};

export const getActivityHeatmap = async (days = 90): Promise<DailyActivityPoint[]> => {
  return commands.statsGetActivityHeatmap(days);
};

export const listKnowledgePoints = async (bankId: number): Promise<KnowledgePoint[]> => {
  return commands.knowledgePointList(bankId);
};

export const createKnowledgePoint = async (
  bankId: number,
  name: string,
  parentId?: number | null,
): Promise<KnowledgePoint> => {
  return commands.knowledgePointCreate(bankId, name, parentId ?? null);
};

export const deleteKnowledgePoint = async (id: number): Promise<SuccessResult> => {
  return commands.knowledgePointDelete(id);
};

export const linkQuestionKnowledgePoints = async (
  questionId: number,
  kpIds: number[],
): Promise<SuccessResult> => {
  return commands.knowledgePointLinkQuestion(questionId, kpIds);
};

export const getKnowledgeMastery = async (bankId?: number | null): Promise<KnowledgeMastery[]> => {
  return commands.knowledgePointGetMastery(bankId ?? null);
};

export const renameKnowledgePoint = async (id: number, name: string): Promise<KnowledgePoint> => {
  return commands.knowledgePointRename(id, name);
};

export const mergeKnowledgePoints = async (
  sourceId: number,
  targetId: number,
): Promise<KnowledgePoint> => {
  return commands.knowledgePointMerge(sourceId, targetId);
};

export const listBankQuestionKnowledgeLinks = async (
  bankId: number,
): Promise<QuestionKnowledgeLink[]> => {
  return commands.knowledgePointListQuestionLinks(bankId);
};

export const getBankKnowledgeOverview = async (bankId: number): Promise<BankKnowledgeOverview> => {
  return commands.knowledgePointGetBankOverview(bankId);
};

export const autoClassifyBankLocal = async (
  bankId: number,
  forceRebuild = false,
): Promise<AutoKnowledgeResult> => {
  return commands.knowledgePointAutoClassifyLocal(bankId, forceRebuild);
};

export const applyAiKnowledgeTaxonomy = async (
  bankId: number,
  assignments: AutoKnowledgeAssignment[],
  replaceAuto = true,
): Promise<AutoKnowledgeResult> => {
  return commands.knowledgePointApplyAiTaxonomy(bankId, assignments, replaceAuto);
};

export const getAutoKnowledgeAiEnabled = async (): Promise<boolean> => {
  return commands.settingsGetAutoKnowledgeAiEnabled();
};

export const setAutoKnowledgeAiEnabled = async (enabled: boolean): Promise<boolean> => {
  return commands.settingsSetAutoKnowledgeAiEnabled(enabled);
};

export const findSemanticDuplicates = async (
  bankId: number,
  threshold = 0.72,
): Promise<SemanticDedupResult> => {
  return commands.questionFindSemanticDuplicates(bankId, threshold);
};

export const findSimilarQuestions = async (
  questionId: number,
  limit = 5,
): Promise<SimilarQuestion[]> => {
  const raw = await commands.questionFindSimilar(questionId, limit);
  return safeValidate(SimilarQuestionListSchema, raw, 'findSimilarQuestions');
};

export const searchQuestionsSemantic = async (
  query: string,
  bankId?: number | null,
  limit = 10,
): Promise<SimilarQuestion[]> => {
  const raw = await commands.questionSearchSemantic(bankId ?? null, query, limit);
  return safeValidate(SimilarQuestionListSchema, raw, 'searchQuestionsSemantic');
};

export const getSemanticModelStatus = async (): Promise<SemanticModelStatus> => {
  return commands.semanticModelGetStatus();
};

export const downloadSemanticModel = async (
  source: 'huggingface' | 'hf-mirror' | null,
  onEvent?: (event: SemanticModelDownloadEvent) => void,
): Promise<SemanticModelStatus> => {
  const channel = new Channel<SemanticModelDownloadEvent>();
  channel.onmessage = (event) => {
    onEvent?.(event);
  };
  return commands.semanticModelDownload(source, channel);
};

export const abortSemanticModelDownload = async (): Promise<boolean> => {
  return commands.semanticModelAbortDownload();
};

export const setSemanticModelBackend = async (
  backend: 'ngram' | 'bge-small-zh-v1.5',
): Promise<SemanticModelStatus> => {
  return commands.semanticModelSetBackend(backend);
};

export const deleteSemanticModel = async (): Promise<SemanticModelStatus> => {
  return commands.semanticModelDelete();
};

// ==================== M7 离线排版导出 API ====================

export const previewTypesetBank = async (
  options: TypesetExportOptions,
): Promise<TypesetPreview> => {
  return commands.typesetPreviewBank(options);
};

export const exportTypesetBank = async (
  options: TypesetExportOptions,
): Promise<SaveDialogResult> => {
  return normalizeSaveDialogResult(await commands.typesetExportBank(options));
};

// ==================== M8 DOCX/XLSX 摄取 / Anki / 本地 MCP API ====================

export const selectIngestFile = async (): Promise<FileSelectionResult> => {
  return normalizeFileSelectionResult(await commands.ingestSelectFile());
};

export const parseIngestFile = async (filePath: string): Promise<IngestParseResult> => {
  return commands.ingestParseFile(filePath);
};

export const extractDocumentFile = async (filePath: string): Promise<DocumentExtractResult> => {
  return commands.documentExtractFile(filePath);
};

export const extractDocumentBytes = async (
  fileName: string,
  dataBase64: string,
): Promise<DocumentExtractResult> => {
  return commands.documentExtractBytes(fileName, dataBase64);
};

export const exportAnkiApkg = async (bankId: number): Promise<SaveDialogResult> => {
  return normalizeSaveDialogResult(await commands.ankiExportApkg(bankId));
};

export const getMcpStatus = async (): Promise<McpServerStatus> => {
  return commands.mcpGetStatus();
};

export const startMcpServer = async (port?: number | null): Promise<McpServerStatus> => {
  return commands.mcpStart(port ?? null);
};

export const stopMcpServer = async (): Promise<McpServerStatus> => {
  return commands.mcpStop();
};

export const rotateMcpToken = async (): Promise<McpServerStatus> => {
  return commands.mcpRotateToken();
};

// ==================== 应用内自动更新 API ====================

export const checkAppUpdate = async (): Promise<UpdateCheckResult> => {
  return commands.appCheckUpdate();
};

export const downloadAndInstallAppUpdate = async (
  assetUrl: string,
  assetName: string,
  version: string,
  onProgress?: (progress: UpdateDownloadProgress) => void,
): Promise<UpdateInstallResult> => {
  const channel = new Channel<UpdateDownloadProgress>();
  channel.onmessage = (progress) => {
    onProgress?.(progress);
  };
  return commands.appDownloadAndInstallUpdate(assetUrl, assetName, version, channel);
};

export const openAppReleasePage = async (url: string): Promise<void> => {
  await commands.appOpenReleasePage(url);
};

// ==================== 本地题目图片媒体库 API ====================

export const saveMediaImageBase64 = async (base64Data: string): Promise<SavedMediaAsset> => {
  return commands.mediaSaveImageBase64(base64Data);
};

// ==================== 网页采集伴随窗口 API ====================

export const openWebCollector = async (url?: string | null): Promise<WebCollectorStatus> => {
  return commands.webCollectorOpen(url ?? null);
};

export const navigateWebCollector = async (url: string): Promise<WebCollectorStatus> => {
  return commands.webCollectorNavigate(url);
};

export const runWebCollectorNavAction = async (
  action: WebCollectorNavAction,
): Promise<WebCollectorStatus> => {
  return commands.webCollectorNavAction(action);
};

export const extractWebCollector = async (): Promise<WebCollectorExtractPayload> => {
  return commands.webCollectorExtract();
};

export const listWebCollectorPtaProblemSets = async (): Promise<PtaProblemSetSummary[]> => {
  return commands.webCollectorListPtaProblemSets();
};

export const clearWebCollectorSession = async (): Promise<SuccessResult> => {
  return commands.webCollectorClearSession();
};

export const closeWebCollector = async (): Promise<SuccessResult> => {
  return commands.webCollectorClose();
};

export const subscribeWebCollectorEvent = async (
  handler: (event: WebCollectorEvent) => void,
): Promise<() => void> => {
  return events.webCollectorEvent.listen((event) => handler(event.payload));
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
    readImageDataUrl,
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
    listApiProfiles,
    saveApiProfile,
    activateApiProfile,
    deleteApiProfile,
    testApiConnection,
    getWrongBookThreshold,
    setWrongBookThreshold,
    getAutoKnowledgeAiEnabled,
    setAutoKnowledgeAiEnabled,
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
    parseQuestionsFromImages: parseQuestionsFromImagesWithAI,
    gradeAnswer: gradeAnswerWithAI,
    chat: chatWithAI,
    getRuntimeTarget: getAiRuntimeTarget,
    prepareChatContext: prepareAiChatContext,
    streamProxy: streamAiProxy,
    abortProxyStream: abortAiProxyStream,
  },
  aiTools: {
    getQuestionsByIds: getAiToolQuestionsByIds,
    searchQuestions: searchAiToolQuestions,
    listBankQuestions: listAiToolBankQuestions,
    getBankOutline: getAiToolBankOutline,
    getWrongBookAndWeakness: getAiToolWrongBookAndWeakness,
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
    finishSession: finishPracticeSession,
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
  review: {
    getDueQueue: getDueReviewQueue,
    submitRating: submitReviewRating,
    getForecast: getReviewForecast,
    optimizeParameters: optimizeFsrsParameters,
  },
  knowledge: {
    list: listKnowledgePoints,
    create: createKnowledgePoint,
    delete: deleteKnowledgePoint,
    rename: renameKnowledgePoint,
    merge: mergeKnowledgePoints,
    linkQuestion: linkQuestionKnowledgePoints,
    listQuestionLinks: listBankQuestionKnowledgeLinks,
    getBankOverview: getBankKnowledgeOverview,
    autoClassifyLocal: autoClassifyBankLocal,
    applyAiTaxonomy: applyAiKnowledgeTaxonomy,
    getMastery: getKnowledgeMastery,
  },
  semantic: {
    findDuplicates: findSemanticDuplicates,
    findSimilar: findSimilarQuestions,
    search: searchQuestionsSemantic,
    getModelStatus: getSemanticModelStatus,
    downloadModel: downloadSemanticModel,
    abortModelDownload: abortSemanticModelDownload,
    setModelBackend: setSemanticModelBackend,
    deleteModel: deleteSemanticModel,
  },
  typeset: {
    preview: previewTypesetBank,
    export: exportTypesetBank,
  },
  ingest: {
    selectFile: selectIngestFile,
    parseFile: parseIngestFile,
    exportAnkiApkg,
  },
  document: {
    extractFile: extractDocumentFile,
    extractBytes: extractDocumentBytes,
  },
  mcp: {
    getStatus: getMcpStatus,
    start: startMcpServer,
    stop: stopMcpServer,
    rotateToken: rotateMcpToken,
  },
  updater: {
    checkUpdate: checkAppUpdate,
    downloadAndInstall: downloadAndInstallAppUpdate,
    openReleasePage: openAppReleasePage,
  },
  media: {
    saveImageBase64: saveMediaImageBase64,
  },
  webCollector: {
    open: openWebCollector,
    navigate: navigateWebCollector,
    navAction: runWebCollectorNavAction,
    extract: extractWebCollector,
    listPtaProblemSets: listWebCollectorPtaProblemSets,
    clearSession: clearWebCollectorSession,
    close: closeWebCollector,
    subscribe: subscribeWebCollectorEvent,
  },
};
