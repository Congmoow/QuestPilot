import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  buildQuestionFingerprint,
  mergeQuestionsWithDedup,
  normalizeCollectedQuestions,
} from '../../../src/features/web-collector/utils/normalizeExtracted';

const IMG_A = '0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef.png';
const IMG_B = 'fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210.png';

describe('学习通网页采集规范化与跨作业去重', () => {
  it('web_collector_extract.js 语法合法且包含学习通双代与安全检测逻辑', () => {
    const scriptPath = path.resolve(
      import.meta.dirname,
      '../../../src-tauri/src/commands/web_collector_extract.js',
    );
    const source = fs.readFileSync(scriptPath, 'utf8');
    // 使用 Function 构造器静态校验完整 JS 语法
    expect(() => new Function(`return (${source});`)).not.toThrow();
    expect(source).toContain('extractChaoxingV2');
    expect(source).toContain('extractChaoxingV1');
    expect(source).toContain('font-cxsecret');
    expect(source).toContain('[[QP_IMG:');
  });

  it('严格保留未公开答案留空状态（绝不混入错答），并正确规范化五种题型', () => {
    const batch = normalizeCollectedQuestions([
      {
        type: 'single',
        content: `如图所示滤波方式为？\n![配图](qp-media://${IMG_A})`,
        options: [
          { id: 'a', text: '均值滤波' },
          { id: 'b', text: '双边滤波' },
        ],
        answer: 'b',
        analysis: '双边滤波保边去噪',
        answerUncertain: false,
        imageCount: 1,
      },
      {
        type: 'multiple',
        content: '以下属于边缘检测算子的有？',
        options: [
          { id: 'A', text: 'Sobel' },
          { id: 'B', text: 'Canny' },
          { id: 'C', text: 'JPEG' },
        ],
        answer: 'A, B',
        analysis: '',
        answerUncertain: false,
        imageCount: 0,
      },
      {
        type: 'boolean',
        content: '直方图包含图像的空间位置信息。',
        options: [],
        answer: '×',
        analysis: '',
        answerUncertain: false,
        imageCount: 0,
      },
      {
        type: 'fill',
        content: 'Canny 检测包含 ___ 抑制与 ___ 连接。',
        options: [],
        answer: '非极大值，双阈值',
        analysis: '',
        answerUncertain: false,
        imageCount: 0,
      },
      {
        type: 'single',
        content: '这道题页面未公开正确答案且学生答错',
        options: [
          { id: 'A', text: '选项一' },
          { id: 'B', text: '选项二' },
        ],
        answer: 'A',
        analysis: '',
        answerUncertain: true,
        imageCount: 0,
      },
    ]);

    expect(batch.questions).toHaveLength(5);
    expect(batch.imageQuestionCount).toBe(1);
    expect(batch.uncertainCount).toBe(1);
    expect(batch.questions[0].answer).toBe('B');
    expect(batch.questions[0].options?.[0].id).toBe('A');
    expect(batch.questions[1].answer).toBe('A|B');
    expect(batch.questions[2].answer).toBe('错误');
    expect(batch.questions[3].answer).toBe('非极大值|双阈值');
    // answerUncertain=true 时必须强制置空，防止错答入库
    expect(batch.questions[4].answer).toBe('');
  });

  it('追加采集按内容指纹自动去重，且同文不同图绝不误判为重复题', () => {
    const q1 = {
      type: 'single' as const,
      content: `如图所示，输出波形为？\n![图1](qp-media://${IMG_A})`,
      options: [
        { id: 'A', text: '高电平' },
        { id: 'B', text: '低电平' },
      ],
      answer: 'A',
      analysis: '',
    };
    const q1DupWithExtraSpaces = {
      ...q1,
      content: `如图所示，输出波形为？   \n![图1](qp-media://${IMG_A})`,
    };
    const q2SameTextDiffImage = {
      ...q1,
      content: `如图所示，输出波形为？\n![图1](qp-media://${IMG_B})`,
      answer: 'B',
    };

    expect(buildQuestionFingerprint(q1)).toBe(buildQuestionFingerprint(q1DupWithExtraSpaces));
    expect(buildQuestionFingerprint(q1)).not.toBe(buildQuestionFingerprint(q2SameTextDiffImage));

    const merged = mergeQuestionsWithDedup([q1], [q1DupWithExtraSpaces, q2SameTextDiffImage], true);
    expect(merged.addedCount).toBe(1);
    expect(merged.skippedCount).toBe(1);
    expect(merged.merged).toHaveLength(2);
  });
});
