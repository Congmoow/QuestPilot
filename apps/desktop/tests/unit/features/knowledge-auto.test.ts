import { beforeEach, describe, expect, it, vi } from 'vitest';

const mockGetBankOverview = vi.fn();
const mockAutoClassifyLocal = vi.fn();
const mockGetApiConfig = vi.fn();
const mockGetAutoKnowledgeAiEnabled = vi.fn();
const mockRunAiBankTaxonomy = vi.fn();

vi.mock('../../../src/api', () => ({
  default: {
    knowledge: {
      getBankOverview: (...args: unknown[]) => mockGetBankOverview(...args),
      autoClassifyLocal: (...args: unknown[]) => mockAutoClassifyLocal(...args),
    },
    settings: {
      getApiConfig: (...args: unknown[]) => mockGetApiConfig(...args),
      getAutoKnowledgeAiEnabled: (...args: unknown[]) => mockGetAutoKnowledgeAiEnabled(...args),
    },
  },
}));

vi.mock('../../../src/features/knowledge/aiTaxonomyRunner', () => ({
  runAiBankTaxonomy: (...args: unknown[]) => mockRunAiBankTaxonomy(...args),
}));

import {
  __resetAutoClassifyStateForTests,
  syncAllBanksKnowledgeInBackground,
  syncBankKnowledgeInBackground,
} from '../../../src/features/knowledge/autoClassify';

describe('knowledge autoClassify coordinator', () => {
  beforeEach(() => {
    __resetAutoClassifyStateForTests();
    vi.clearAllMocks();
  });

  it('uses offline local clustering automatically when no API key is configured', async () => {
    mockGetBankOverview.mockResolvedValue({
      bankId: 1,
      totalQuestions: 12,
      linkedQuestions: 0,
      unlinkedQuestions: 12,
      manualPointCount: 0,
      autoAiPointCount: 0,
      autoLocalPointCount: 0,
    });
    mockGetApiConfig.mockResolvedValue({ hasApiKey: false, apiKey: '' });
    mockGetAutoKnowledgeAiEnabled.mockResolvedValue(true);
    mockAutoClassifyLocal.mockResolvedValue({
      bankId: 1,
      mode: 'auto_local',
      createdPoints: 4,
      linkedQuestions: 12,
      skippedManualQuestions: 0,
      replayedPoints: 4,
    });

    const res = await syncBankKnowledgeInBackground(1);
    expect(res?.mode).toBe('auto_local');
    expect(res?.createdPoints).toBe(4);
    expect(mockAutoClassifyLocal).toHaveBeenCalledWith(1, false);
    expect(mockRunAiBankTaxonomy).not.toHaveBeenCalled();
  });

  it('skips work when all questions are already classified with manual or AI taxonomy', async () => {
    mockGetBankOverview.mockResolvedValue({
      bankId: 2,
      totalQuestions: 10,
      linkedQuestions: 10,
      unlinkedQuestions: 0,
      manualPointCount: 3,
      autoAiPointCount: 0,
      autoLocalPointCount: 0,
    });
    mockGetApiConfig.mockResolvedValue({ hasApiKey: true, apiKey: '' });
    mockGetAutoKnowledgeAiEnabled.mockResolvedValue(true);

    const res = await syncBankKnowledgeInBackground(2);
    expect(res).toBeNull();
    expect(mockRunAiBankTaxonomy).not.toHaveBeenCalled();
    expect(mockAutoClassifyLocal).not.toHaveBeenCalled();
  });

  it('uses local incremental centroid assignment for small (<5) unlinked additions even with API key', async () => {
    mockGetBankOverview.mockResolvedValue({
      bankId: 3,
      totalQuestions: 22,
      linkedQuestions: 20,
      unlinkedQuestions: 2,
      manualPointCount: 0,
      autoAiPointCount: 5,
      autoLocalPointCount: 0,
    });
    mockGetApiConfig.mockResolvedValue({ hasApiKey: true, apiKey: '' });
    mockGetAutoKnowledgeAiEnabled.mockResolvedValue(true);
    mockAutoClassifyLocal.mockResolvedValue({
      bankId: 3,
      mode: 'auto_local',
      createdPoints: 0,
      linkedQuestions: 2,
      skippedManualQuestions: 0,
      replayedPoints: 5,
    });

    const res = await syncBankKnowledgeInBackground(3);
    expect(res?.linkedQuestions).toBe(2);
    expect(mockAutoClassifyLocal).toHaveBeenCalledWith(3, false);
    expect(mockRunAiBankTaxonomy).not.toHaveBeenCalled();
  });

  it('falls back silently to local clustering and enters cooldown if AI taxonomy fails', async () => {
    mockGetBankOverview.mockResolvedValue({
      bankId: 4,
      totalQuestions: 15,
      linkedQuestions: 0,
      unlinkedQuestions: 15,
      manualPointCount: 0,
      autoAiPointCount: 0,
      autoLocalPointCount: 0,
    });
    mockGetApiConfig.mockResolvedValue({ hasApiKey: true, apiKey: '' });
    mockGetAutoKnowledgeAiEnabled.mockResolvedValue(true);
    mockRunAiBankTaxonomy.mockRejectedValue(new Error('network down'));
    mockAutoClassifyLocal.mockResolvedValue({
      bankId: 4,
      mode: 'auto_local',
      createdPoints: 4,
      linkedQuestions: 15,
      skippedManualQuestions: 0,
      replayedPoints: 4,
    });

    const first = await syncBankKnowledgeInBackground(4);
    expect(first?.mode).toBe('auto_local');
    expect(mockRunAiBankTaxonomy).toHaveBeenCalledTimes(1);

    // 冷却期内再次触发（如新增题）直接走本地聚类，不再重复请求失败的 AI 接口
    const second = await syncBankKnowledgeInBackground(4);
    expect(second?.mode).toBe('auto_local');
    expect(mockRunAiBankTaxonomy).toHaveBeenCalledTimes(1);
    expect(mockAutoClassifyLocal).toHaveBeenCalledTimes(2);
  });

  it('respects user toggle when auto AI knowledge classification is disabled', async () => {
    mockGetBankOverview.mockResolvedValue({
      bankId: 5,
      totalQuestions: 18,
      linkedQuestions: 0,
      unlinkedQuestions: 18,
      manualPointCount: 0,
      autoAiPointCount: 0,
      autoLocalPointCount: 0,
    });
    mockGetApiConfig.mockResolvedValue({ hasApiKey: true, apiKey: '' });
    mockGetAutoKnowledgeAiEnabled.mockResolvedValue(false);
    mockAutoClassifyLocal.mockResolvedValue({
      bankId: 5,
      mode: 'auto_local',
      createdPoints: 5,
      linkedQuestions: 18,
      skippedManualQuestions: 0,
      replayedPoints: 5,
    });

    const changed = await syncAllBanksKnowledgeInBackground([
      { id: 5, questionCount: 18 },
      { id: 6, questionCount: 0 },
    ]);
    expect(changed).toBe(true);
    expect(mockRunAiBankTaxonomy).not.toHaveBeenCalled();
    expect(mockAutoClassifyLocal).toHaveBeenCalledTimes(1);
  });
});
