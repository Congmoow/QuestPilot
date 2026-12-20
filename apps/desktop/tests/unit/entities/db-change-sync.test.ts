import { describe, expect, it } from 'vitest';
import {
  queryKeyPrefixesForTables,
  requiresFullRefresh,
} from '../../../src/entities/db/useDbChangeSync';

describe('SQLite 实时变更流到 TanStack Query 缓存失效映射', () => {
  it('题库与题目变更映射至关联查询并自动去重', () => {
    const keys = queryKeyPrefixesForTables(['banks', 'questions']);
    expect(keys).toEqual([
      ['questionBanks'],
      ['dashboard'],
      ['wrongBook'],
      ['review'],
      ['knowledge'],
      ['questions'],
    ]);
  });

  it('错题复习状态与练习记录变更刷新错题本、复习队列和仪表盘', () => {
    const keys = queryKeyPrefixesForTables(['practice_sessions', 'review_states']);
    expect(keys).toEqual([['dashboard'], ['wrongBook'], ['review']]);
  });

  it('知识点与 BKT 掌握度变更刷新知识与看板缓存', () => {
    const keys = queryKeyPrefixesForTables(['knowledge_points', 'mastery_states']);
    expect(keys).toEqual([['knowledge'], ['dashboard']]);
  });

  it('Prompt、聊天与设置变更精确映射到各自缓存域并忽略未知表', () => {
    const keys = queryKeyPrefixesForTables(['ai_prompts', 'chat_threads', 'settings', 'unknown']);
    expect(keys).toEqual([['prompts'], ['chatHistory'], ['settings']]);
  });

  it('change_log 水位推进触发 fullRefresh 判定', () => {
    expect(requiresFullRefresh({ latestSeq: 120, events: [], fullRefresh: true })).toBe(true);
    expect(requiresFullRefresh({ latestSeq: 120, events: [] })).toBe(false);
    expect(requiresFullRefresh({ latestSeq: 120, events: [], fullRefresh: false })).toBe(false);
  });
});
