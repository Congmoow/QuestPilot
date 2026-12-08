import { describe, expect, it } from 'vitest';
import {
  areMathExpressionsEquivalent,
  areMathExpressionsEquivalentSync,
  preloadMathEngine,
} from '../../../src/lib/mathGrading';
import { isFillAnswerCorrect } from '../../../src/lib/practiceHelpers';

describe('CortexJS Compute Engine symbolic math grading', () => {
  it('recognizes equivalent fractions, decimals, radicals and algebraic expansions', async () => {
    expect(await areMathExpressionsEquivalent('\\frac{1}{2}', '0.5')).toBe(true);
    expect(await areMathExpressionsEquivalent('$x^2 - 1$', '(x - 1)(x + 1)')).toBe(true);
    expect(await areMathExpressionsEquivalent('\\sqrt{9}', '3')).toBe(true);
    expect(await areMathExpressionsEquivalent('2x + 3x', '5x')).toBe(true);
    expect(await areMathExpressionsEquivalent('\\sin^2(x) + \\cos^2(x)', '1')).toBe(true);
    expect(await areMathExpressionsEquivalent('a(b + c)', 'ab + ac')).toBe(true);
  });

  it('rejects non-equivalent mathematical expressions and plain non-matching text', async () => {
    expect(await areMathExpressionsEquivalent('\\frac{1}{3}', '0.5')).toBe(false);
    expect(await areMathExpressionsEquivalent('x^2 + 1', '(x - 1)(x + 1)')).toBe(false);
    expect(await areMathExpressionsEquivalent('进程', '线程')).toBe(false);
  });

  it('integrates synchronously with isFillAnswerCorrect once engine is preloaded', async () => {
    await preloadMathEngine();
    expect(areMathExpressionsEquivalentSync('\\frac{2}{4}', '0.5')).toBe(true);
    expect(
      isFillAnswerCorrect(
        { content: '计算定积分结果为 ___，因式分解为 ___', answer: '\\frac{1}{2}|x^2-1' },
        ['0.5', '(x-1)(x+1)'],
      ),
    ).toBe(true);
    expect(
      isFillAnswerCorrect({ content: '计算结果为 ___', answer: '\\frac{1}{2}' }, ['0.75']),
    ).toBe(false);
  });
});
