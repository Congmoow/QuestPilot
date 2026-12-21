/**
 * 前端 API 调用层（领域模块聚合门面）
 * 所有桌面命令与实时事件均由 Rust `tauri-specta` 生成的 `@questpilot/bindings` 强类型契约驱动。
 */

export type * from './types';
export * from './modules/banks';
export {
  createQuestion,
  createQuestionsBatch,
  getQuestionsByBankId,
  getRandomQuestions,
  getQuestionById,
  updateQuestion,
  deleteQuestions,
  restoreQuestions,
  listTrashQuestions,
  listQuestionRevisions,
  searchQuestions,
  findDuplicates,
  findSemanticDuplicates,
  findSimilarQuestions,
  searchQuestionsSemantic,
} from './modules/questions';
export * from './modules/practice';
export * from './modules/wrongBook';
export * from './modules/review';
export * from './modules/knowledge';
export * from './modules/ai';
export * from './modules/settings';
export * from './modules/files';
export * from './modules/system';

import * as banks from './modules/banks';
import * as q from './modules/questions';
import * as practice from './modules/practice';
import * as wrongBook from './modules/wrongBook';
import * as review from './modules/review';
import * as knowledge from './modules/knowledge';
import * as ai from './modules/ai';
import * as settings from './modules/settings';
import * as files from './modules/files';
import * as system from './modules/system';

const api = {
  questionBank: {
    create: banks.createQuestionBank,
    getAll: banks.getAllQuestionBanks,
    getById: banks.getQuestionBankById,
    update: banks.updateQuestionBank,
    delete: banks.deleteQuestionBank,
  },
  question: {
    create: q.createQuestion,
    createBatch: q.createQuestionsBatch,
    getByBankId: q.getQuestionsByBankId,
    getRandom: q.getRandomQuestions,
    getById: q.getQuestionById,
    update: q.updateQuestion,
    delete: q.deleteQuestions,
    restore: q.restoreQuestions,
    listTrash: q.listTrashQuestions,
    listRevisions: q.listQuestionRevisions,
    search: q.searchQuestions,
  },
  csv: {
    downloadTemplate: files.downloadCsvTemplate,
    selectFile: files.selectCsvFile,
    parseFile: files.parseCsvFile,
    import: files.importQuestions,
    export: files.exportQuestionBank,
  },
  toml: { selectFile: files.selectTomlFile, parseFile: files.parseTomlFile },
  icon: { getFileIcon: files.getFileIcon },
  file: { readText: files.readTextFile, readImageDataUrl: files.readImageDataUrl },
  stats: {
    getDashboard: system.getDashboardStats,
    getOperationLogs: system.getOperationLogs,
    getTypeDistribution: system.getTypeDistribution,
  },
  db: {
    healthStatus: system.getDbHealthStatus,
    listChangesSince: system.listDbChangesSince,
    subscribeChanges: system.subscribeDbChanges,
    listenChangedEvent: system.listenDbChangedEvent,
    createSnapshot: system.createDbSnapshot,
  },
  settings: {
    getTheme: settings.getTheme,
    setTheme: settings.setTheme,
    getLocale: settings.getLocale,
    setLocale: settings.setLocale,
    getApiConfig: settings.getApiConfig,
    setApiConfig: settings.setApiConfig,
    listApiProfiles: settings.listApiProfiles,
    saveApiProfile: settings.saveApiProfile,
    activateApiProfile: settings.activateApiProfile,
    deleteApiProfile: settings.deleteApiProfile,
    testApiConnection: settings.testApiConnection,
    getWrongBookThreshold: settings.getWrongBookThreshold,
    setWrongBookThreshold: settings.setWrongBookThreshold,
    getAutoKnowledgeAiEnabled: settings.getAutoKnowledgeAiEnabled,
    setAutoKnowledgeAiEnabled: settings.setAutoKnowledgeAiEnabled,
  },
  migration: {
    getRuntimeName: system.getRuntimeName,
    getLegacyStatus: system.getLegacyDatabaseStatus,
    backupAndReplaceFromLegacy: system.backupAndReplaceFromLegacy,
  },
  draft: { save: settings.saveDraft, load: settings.loadDraft, clear: settings.clearDraft },
  ai: {
    parseQuestions: ai.parseQuestionsWithAI,
    parseQuestionsFromImages: ai.parseQuestionsFromImagesWithAI,
    gradeAnswer: ai.gradeAnswerWithAI,
    chat: ai.chatWithAI,
    getRuntimeTarget: ai.getAiRuntimeTarget,
    prepareChatContext: ai.prepareAiChatContext,
    streamProxy: ai.streamAiProxy,
    abortProxyStream: ai.abortAiProxyStream,
  },
  aiTools: {
    getQuestionsByIds: ai.getAiToolQuestionsByIds,
    searchQuestions: ai.searchAiToolQuestions,
    listBankQuestions: ai.listAiToolBankQuestions,
    getBankOutline: ai.getAiToolBankOutline,
    getWrongBookAndWeakness: ai.getAiToolWrongBookAndWeakness,
  },
  prompt: {
    getAll: ai.getAllPrompts,
    getById: ai.getPromptById,
    create: ai.createPrompt,
    update: ai.updatePrompt,
    delete: ai.deletePrompt,
  },
  chatHistory: {
    save: ai.saveChatHistory,
    update: ai.updateChatHistory,
    getAll: ai.getAllChatHistory,
    getById: ai.getChatHistoryById,
    delete: ai.deleteChatHistory,
  },
  practice: {
    saveRecord: practice.savePracticeRecord,
    finishSession: practice.finishPracticeSession,
    getRecords: practice.getPracticeRecords,
    getAllStats: practice.getAllPracticeStats,
  },
  wrongBook: {
    getCountsByBank: wrongBook.getWrongBookCountsByBank,
    getItems: wrongBook.getWrongBookItems,
    getRandomQuestions: wrongBook.getRandomWrongBookQuestions,
    updateFromPractice: wrongBook.updateWrongBookFromPractice,
    removeItem: wrongBook.removeWrongBookItem,
    clear: wrongBook.clearWrongBook,
  },
  review: {
    getDueQueue: review.getDueReviewQueue,
    submitRating: review.submitReviewRating,
    getForecast: review.getReviewForecast,
    optimizeParameters: review.optimizeFsrsParameters,
  },
  knowledge: {
    list: knowledge.listKnowledgePoints,
    create: knowledge.createKnowledgePoint,
    delete: knowledge.deleteKnowledgePoint,
    rename: knowledge.renameKnowledgePoint,
    merge: knowledge.mergeKnowledgePoints,
    linkQuestion: knowledge.linkQuestionKnowledgePoints,
    listQuestionLinks: knowledge.listBankQuestionKnowledgeLinks,
    getBankOverview: knowledge.getBankKnowledgeOverview,
    autoClassifyLocal: knowledge.autoClassifyBankLocal,
    applyAiTaxonomy: knowledge.applyAiKnowledgeTaxonomy,
    getMastery: knowledge.getKnowledgeMastery,
  },
  semantic: {
    findDuplicates: q.findSemanticDuplicates,
    findSimilar: q.findSimilarQuestions,
    search: q.searchQuestionsSemantic,
    getModelStatus: system.getSemanticModelStatus,
    downloadModel: system.downloadSemanticModel,
    abortModelDownload: system.abortSemanticModelDownload,
    setModelBackend: system.setSemanticModelBackend,
    deleteModel: system.deleteSemanticModel,
  },
  typeset: { preview: files.previewTypesetBank, export: files.exportTypesetBank },
  ingest: {
    selectFile: files.selectIngestFile,
    parseFile: files.parseIngestFile,
    exportAnkiApkg: files.exportAnkiApkg,
  },
  document: { extractFile: files.extractDocumentFile, extractBytes: files.extractDocumentBytes },
  mcp: {
    getStatus: system.getMcpStatus,
    start: system.startMcpServer,
    stop: system.stopMcpServer,
    rotateToken: system.rotateMcpToken,
  },
  updater: {
    checkUpdate: system.checkAppUpdate,
    downloadAndInstall: system.downloadAndInstallAppUpdate,
    openReleasePage: system.openAppReleasePage,
  },
  media: { saveImageBase64: files.saveMediaImageBase64 },
  webCollector: {
    open: system.openWebCollector,
    navigate: system.navigateWebCollector,
    navAction: system.runWebCollectorNavAction,
    extract: system.extractWebCollector,
    listPtaProblemSets: system.listWebCollectorPtaProblemSets,
    clearSession: system.clearWebCollectorSession,
    close: system.closeWebCollector,
    subscribe: system.subscribeWebCollectorEvent,
  },
};

export default api;
