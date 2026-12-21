import { Channel } from '@tauri-apps/api/core';
import {
  commands,
  type AiChatContextOptions,
  type AiGradeAnswerInput,
  type AiGradeAnswerResult,
  type AiImageInput,
  type Value as JsonValue,
} from '@questpilot/bindings';
import { AiChatResultSchema, AiParseResultSchema, safeValidate, strictValidate } from '../schemas';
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
  ChatHistory,
  PreparedAiChatContext,
  Prompt,
  SuccessResult,
} from '../types';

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
