import type { z } from 'zod';
import type {
  AiChatContextOptions,
  AiFileAttachment,
  AiGradeAnswerInput,
  AiGradeAnswerResult,
  AiImageInput,
  AiMessage as BindingAiMessage,
  AiProxyStreamEvent,
  AiProxyStreamRequest,
  AiRuntimeTarget,
  AiToolBankOutlinePage,
  AiToolQuestionItem,
  AiToolQuestionOutlineItem,
  AiToolQuestionPage,
  AiToolSearchResult,
  AiToolStudyDiagnosis,
  AiToolWeakKnowledgePoint,
  AiToolWrongItem,
  ApiConfig,
  AppError,
  AutoKnowledgeAssignment,
  AutoKnowledgeResult,
  BankKnowledgeOverview,
  ChangeEvent,
  CreatePromptInput,
  CreateQuestionBankInput,
  DailyActivityPoint,
  DbChangedBatch,
  DbHealthStatus,
  DedupResult as BindingDedupResult,
  DocumentExtractResult,
  DueReviewItem as BindingDueReviewItem,
  DuplicateGroup as BindingDuplicateGroup,
  ErrorCode,
  ExtractedDocumentImage,
  FsrsForecastDay,
  FsrsOptimizationResult,
  FsrsRating,
  FsrsReviewOutcome,
  IngestParseResult,
  KnowledgeMastery,
  KnowledgePoint,
  LegacyDatabaseCandidate as BindingLegacyDatabaseCandidate,
  LegacyDatabaseReplaceResult as BindingLegacyDatabaseReplaceResult,
  LegacyDatabaseStatus as BindingLegacyDatabaseStatus,
  McpServerStatus,
  OperationLog as BindingOperationLog,
  PracticeRecord as BindingPracticeRecord,
  PracticeRecordInput as BindingPracticeRecordInput,
  PracticeStats as BindingPracticeStats,
  PreparedAiChatContext,
  Prompt as BindingPrompt,
  PtaProblemSetSummary,
  PublicApiConfig,
  PublicApiProfile,
  QuestionKind,
  QuestionKnowledgeLink,
  QuestionRecord,
  QuestionRevision,
  ReviewCardState,
  ReviewState,
  SaveApiProfileInput,
  SavedMediaAsset,
  SemanticDedupResult,
  SemanticDuplicateGroup,
  SemanticModelDownloadEvent,
  SemanticModelStatus,
  SimilarQuestion as BindingSimilarQuestion,
  SnapshotResult,
  SuccessResult,
  TestApiConfigInput,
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
  WebCollectorRawOption,
  WebCollectorRawQuestion,
  WebCollectorStatus,
  WrongBookCount,
  WrongBookItem as BindingWrongBookItem,
  WrongBookPracticeResult as BindingWrongBookPracticeResult,
} from '@questpilot/bindings';
import type {
  QuestionTypeSchema,
  ThemeTypeSchema,
  QuestionBankSchema,
  QuestionOptionSchema,
  QuestionSchema,
  AiParseResultSchema,
} from './schemas';

export type {
  AiChatContextOptions,
  AiFileAttachment,
  AiGradeAnswerInput,
  AiGradeAnswerResult,
  AiImageInput,
  AiProxyStreamEvent,
  AiProxyStreamRequest,
  AiRuntimeTarget,
  AiToolBankOutlinePage,
  AiToolQuestionItem,
  AiToolQuestionOutlineItem,
  AiToolQuestionPage,
  AiToolSearchResult,
  AiToolStudyDiagnosis,
  AiToolWeakKnowledgePoint,
  AiToolWrongItem,
  ApiConfig,
  AppError,
  AutoKnowledgeAssignment,
  AutoKnowledgeResult,
  BankKnowledgeOverview,
  ChangeEvent,
  CreatePromptInput,
  CreateQuestionBankInput,
  DailyActivityPoint,
  DbChangedBatch,
  DbHealthStatus,
  DocumentExtractResult,
  ErrorCode,
  ExtractedDocumentImage,
  FsrsForecastDay,
  FsrsOptimizationResult,
  FsrsRating,
  FsrsReviewOutcome,
  IngestParseResult,
  KnowledgeMastery,
  KnowledgePoint,
  McpServerStatus,
  PreparedAiChatContext,
  PtaProblemSetSummary,
  PublicApiConfig,
  PublicApiProfile,
  QuestionKind,
  QuestionKnowledgeLink,
  QuestionRecord,
  QuestionRevision,
  ReviewCardState,
  ReviewState,
  SaveApiProfileInput,
  SavedMediaAsset,
  SemanticDedupResult,
  SemanticDuplicateGroup,
  SemanticModelDownloadEvent,
  SemanticModelStatus,
  SnapshotResult,
  SuccessResult,
  TestApiConfigInput,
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
  WebCollectorRawOption,
  WebCollectorRawQuestion,
  WebCollectorStatus,
  WrongBookCount,
};

export type DueReviewItem = Omit<BindingDueReviewItem, 'question'> & {
  question: Question;
};

export type SimilarQuestion = Omit<BindingSimilarQuestion, 'question'> & {
  question: Question;
};

export type LocaleCode = 'zh-CN' | 'en';
export type QuestionType = z.infer<typeof QuestionTypeSchema>;
export type ThemeType = z.infer<typeof ThemeTypeSchema>;
export type QuestionBank = z.infer<typeof QuestionBankSchema>;
export type QuestionOption = z.infer<typeof QuestionOptionSchema>;
export type Question = z.infer<typeof QuestionSchema>;
export type AiParseResult = z.infer<typeof AiParseResultSchema>;

export type OperationLog = BindingOperationLog;
export type AiMessage = BindingAiMessage;
export type PracticeRecordInput = BindingPracticeRecordInput;
export type PracticeRecord = BindingPracticeRecord;
export type PracticeStats = BindingPracticeStats;
export type WrongBookPracticeResult = BindingWrongBookPracticeResult;
export type DuplicateGroup = BindingDuplicateGroup;
export type DedupResult = BindingDedupResult;
export type LegacyDatabaseCandidate = BindingLegacyDatabaseCandidate;
export type LegacyDatabaseStatus = BindingLegacyDatabaseStatus;
export type LegacyDatabaseReplaceResult = Omit<BindingLegacyDatabaseReplaceResult, 'sourcePath'> & {
  sourcePath?: string;
};

export interface CreateQuestionInput {
  bankId?: number;
  type: QuestionType;
  content: string;
  options?: QuestionOption[] | null;
  answer: string;
  analysis?: string | null;
}

export interface PaginatedResult<T> {
  data: T[];
  total: number;
  page: number;
  pageSize: number;
  totalPages: number;
}

export interface QueryOptions {
  page?: number;
  pageSize?: number;
  type?: QuestionType | null;
}

export interface DashboardStats {
  totalQuestions: number;
  todayQuestions: number;
  weekQuestions: number;
  typeDistribution: Array<{ type: QuestionType; count: number }>;
}

export interface DraftData {
  type: QuestionType;
  content: string;
  options?: QuestionOption[];
  answer?: string;
  answers?: string[];
  fillAnswers?: string[];
  analysis?: string;
  savedAt: string;
}

export interface ParseError {
  row?: number;
  index?: number;
  field?: string;
  message: string;
}

export interface ParseResult {
  valid: CreateQuestionInput[];
  errors: ParseError[];
  totalRows: number;
}

export interface ImportResult {
  success: number;
  failed: number;
  errors: ParseError[];
}

export interface FileSelectionResult {
  success: boolean;
  canceled: boolean;
  filePath: string | null;
}

export interface SaveDialogResult {
  success: boolean;
  canceled: boolean;
  filePath?: string;
  count?: number;
}

export interface ApiConnectionResult {
  success: boolean;
  message?: string;
}

export interface AiStudyContextSummary {
  enabled: boolean;
  bankCount: number;
  totalQuestions: number;
  wrongCount: number;
  dueReviewCount: number;
  matchedQuestionCount: number;
  focusedBankName?: string | null;
}

export interface AiChatResult {
  success: boolean;
  message?: string;
  content: string;
  contextSummary?: AiStudyContextSummary;
}

export type Prompt = Omit<BindingPrompt, 'isDefault'> & {
  isDefault?: boolean;
};

export interface ChatHistory {
  id: number;
  title?: string | null;
  messages: unknown;
  promptId?: number | null;
  createdAt: string;
  updatedAt: string;
}

export type WrongBookItem = Omit<BindingWrongBookItem, 'question'> & {
  question: Question;
};
