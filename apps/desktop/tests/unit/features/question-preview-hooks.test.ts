import { describe, expect, it } from 'vitest';
import type { Question, SemanticDuplicateGroup } from '../../../src/api';
import { buildExamExportOptions } from '../../../src/features/question-preview/hooks/useExamExport';
import {
  enrichSemanticDuplicateGroups,
  normalizeAiDuplicateGroups,
} from '../../../src/features/question-preview/hooks/useDuplicateCheck';

const question = (id: number, content = `题目 ${id}`): Question => ({
  id,
  bankId: 1,
  type: 'single',
  content,
  options: null,
  answer: 'A',
  analysis: null,
  createdAt: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-01T00:00:00Z',
});

describe('question preview orchestration pure conversions', () => {
  it('builds the exact export payload used by preview and export actions', () => {
    expect(
      buildExamExportOptions(
        {
          bankId: 3,
          title: ' 数据结构 ',
          subtitle: null,
          template: 'a4Standard',
          answerMode: 'withAnswers',
          showSealingLine: true,
          questionIds: [7, 9],
        },
        'pdf',
      ),
    ).toEqual({
      bankId: 3,
      title: ' 数据结构 ',
      subtitle: null,
      template: 'a4Standard',
      answerMode: 'withAnswers',
      showSealingLine: true,
      questionIds: [7, 9],
      format: 'pdf',
    });
  });

  it('keeps only valid unique AI duplicate IDs and chooses the earliest ID', () => {
    const groups = normalizeAiDuplicateGroups(
      { groups: [{ ids: [2, 1, 2, 99], reason: '等价' }] },
      [question(1), question(2)],
    );

    expect(groups).toEqual([
      {
        keepId: 1,
        duplicateIds: [2],
        sampleContent: '题目 1',
        count: 2,
        reason: '等价',
        items: [
          { id: 1, content: '题目 1', answer: 'A', isKeep: true },
          { id: 2, content: '题目 2', answer: 'A', isKeep: false },
        ],
      },
    ]);
  });

  it('rejects coercible values and IDs outside the submitted scope', () => {
    expect(
      normalizeAiDuplicateGroups(
        {
          groups: [
            { ids: [true, [1], null, ' 1 '], reason: '非法类型' },
            { ids: ['1.0', '2'], reason: '非法格式' },
            { ids: ['1', '3'], reason: '未发送题目' },
          ],
        },
        [question(1), question(2), question(3)],
        [[1, 2]],
      ),
    ).toEqual([]);
  });

  it('keeps valid decimal IDs only when they belong to one recalled group', () => {
    const groups = normalizeAiDuplicateGroups(
      {
        groups: [
          { ids: ['1', 2], reason: '同一召回组' },
          { ids: [1, 3], reason: '跨召回组' },
        ],
      },
      [question(1), question(2), question(3)],
      [[1, 2], [3]],
    );

    expect(groups).toHaveLength(1);
    expect(groups[0]?.duplicateIds).toEqual([2]);
  });

  it('enriches semantic groups with local question comparison rows', () => {
    const groups = enrichSemanticDuplicateGroups(
      [
        {
          keepId: 1,
          duplicateIds: [2],
          sampleContent: '题目 1',
          count: 2,
          avgSimilarity: 0.83,
        } satisfies SemanticDuplicateGroup,
      ],
      [question(1), question(2)],
      true,
    );

    expect(groups[0]).toMatchObject({
      reason: 'BGE-Small-ZH 语义相似度 83%',
      items: [
        { id: 1, isKeep: true },
        { id: 2, isKeep: false },
      ],
    });
  });
});
