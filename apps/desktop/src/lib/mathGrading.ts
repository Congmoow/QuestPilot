/**
 * 符号代数等价判分引擎（基于 `@cortex-js/compute-engine/latex-syntax` MathJSON AST + 纯函数求值器）。
 *
 * 相比全量 `compute-engine`（含 6.8 MB RUBI 积分规则库），仅按需动态加载轻量 `latex-syntax`
 * 解析器（~130 KB gzip，不进入首屏包）并结合无 `eval` 的纯 MathJSON 解释器 + 多点 Schwartz-Zippel
 * 代数恒等检验，可在毫秒内离线判定分数、小数、根式、多项式因式分解、三角恒等式及多元代数表达式等价性。
 */

import type { MathJsonExpression } from '@cortex-js/compute-engine/latex-syntax';

type LatexParseFn = (latex: string) => MathJsonExpression | null;

let cachedParseLatex: LatexParseFn | null = null;
let loadingPromise: Promise<LatexParseFn | null> | null = null;

const CJK_RE = /[\u3400-\u9FFF\uF900-\uFAFF]/;
const MATH_SIGNAL_RE = /[0-9\\^_/*+\-=()[\]{}]/;

const KNOWN_CONSTANTS: Record<string, number> = {
  Pi: Math.PI,
  ExponentialE: Math.E,
  GoldenRatio: (1 + Math.sqrt(5)) / 2,
  Half: 0.5,
};

const SAMPLE_BASES = [0.37191, 1.19373, 2.41837, -0.73197, 1.82713, 0.86249, -1.61803];

function stripMathDelimiters(raw: string): string {
  let s = raw.trim();
  if (s.startsWith('$$') && s.endsWith('$$') && s.length > 4) {
    s = s.slice(2, -2).trim();
  } else if (s.startsWith('$') && s.endsWith('$') && s.length > 2) {
    s = s.slice(1, -1).trim();
  } else if (s.startsWith('\\(') && s.endsWith('\\)') && s.length > 4) {
    s = s.slice(2, -2).trim();
  } else if (s.startsWith('\\[') && s.endsWith('\\]') && s.length > 4) {
    s = s.slice(2, -2).trim();
  }
  return s;
}

/**
 * 判断一对填空答案是否适合交给符号代数引擎判分（排除纯中文/纯英文普通单词，避免误判）。
 */
export function looksLikeMathExpressionPair(a: string, b: string): boolean {
  const ca = stripMathDelimiters(a);
  const cb = stripMathDelimiters(b);
  if (!ca || !cb) return false;
  if (CJK_RE.test(ca) || CJK_RE.test(cb)) return false;
  return MATH_SIGNAL_RE.test(ca) || MATH_SIGNAL_RE.test(cb);
}

/**
 * 预加载 `@cortex-js/compute-engine/latex-syntax` 解析器单例（可安全重复调用）。
 */
export async function preloadMathEngine(): Promise<LatexParseFn | null> {
  if (cachedParseLatex) return cachedParseLatex;
  if (!loadingPromise) {
    loadingPromise = import('@cortex-js/compute-engine/latex-syntax')
      .then((mod) => {
        cachedParseLatex = mod.parse;
        return cachedParseLatex;
      })
      .catch(() => null);
  }
  return loadingPromise;
}

function collectVariables(expr: MathJsonExpression, vars: Set<string>): boolean {
  if (typeof expr === 'number') return true;
  if (typeof expr === 'string') {
    if (expr === 'Error' || expr === 'Nothing') return false;
    if (!(expr in KNOWN_CONSTANTS)) {
      vars.add(expr);
    }
    return true;
  }
  if (Array.isArray(expr)) {
    const [head, ...args] = expr;
    if (head === 'Error' || head === 'Sequence') return false;
    if (head === 'InvisibleOperator') {
      return args.every((arg) => collectVariables(arg, vars));
    }
    return args.every((arg) => collectVariables(arg, vars));
  }
  if (expr && typeof expr === 'object' && 'num' in expr) {
    return true;
  }
  return false;
}

function evalMathJson(expr: MathJsonExpression, env: Record<string, number>): number {
  if (typeof expr === 'number') return expr;
  if (typeof expr === 'string') {
    if (expr in KNOWN_CONSTANTS) return KNOWN_CONSTANTS[expr];
    if (expr in env) return env[expr];
    return Number.NaN;
  }
  if (expr && typeof expr === 'object' && !Array.isArray(expr)) {
    if ('num' in expr && typeof expr.num === 'string') {
      return Number(expr.num);
    }
    if ('sym' in expr && typeof expr.sym === 'string') {
      return evalMathJson(expr.sym, env);
    }
    return Number.NaN;
  }
  if (!Array.isArray(expr) || expr.length === 0) return Number.NaN;

  const [head, ...args] = expr;
  const evalArg = (idx: number) => (idx < args.length ? evalMathJson(args[idx], env) : Number.NaN);

  switch (head) {
    case 'Delimiter':
      return evalArg(0);
    case 'Add':
      return args.reduce<number>((sum, item) => sum + evalMathJson(item, env), 0);
    case 'Subtract':
      return evalArg(0) - evalArg(1);
    case 'Negate':
      return -evalArg(0);
    case 'Multiply':
    case 'InvisibleOperator':
      return args.reduce<number>((prod, item) => prod * evalMathJson(item, env), 1);
    case 'Divide':
    case 'Rational':
      return evalArg(0) / evalArg(1);
    case 'Power':
      return Math.pow(evalArg(0), evalArg(1));
    case 'Square': {
      const v = evalArg(0);
      return v * v;
    }
    case 'Sqrt':
      return Math.sqrt(evalArg(0));
    case 'Root':
      return Math.pow(evalArg(0), 1 / evalArg(1));
    case 'Abs':
      return Math.abs(evalArg(0));
    case 'Sin':
      return Math.sin(evalArg(0));
    case 'Cos':
      return Math.cos(evalArg(0));
    case 'Tan':
      return Math.tan(evalArg(0));
    case 'Ln':
      return Math.log(evalArg(0));
    case 'Log':
      return args.length >= 2
        ? Math.log(evalArg(0)) / Math.log(evalArg(1))
        : Math.log10(evalArg(0));
    case 'Exp':
      return Math.exp(evalArg(0));
    default:
      return Number.NaN;
  }
}

function numbersClose(a: number, b: number, relTol = 1e-8): boolean {
  if (!Number.isFinite(a) || !Number.isFinite(b)) return false;
  const scale = Math.max(1, Math.abs(a), Math.abs(b));
  return Math.abs(a - b) <= relTol * scale;
}

function evaluateEquivalence(parseLatex: LatexParseFn, rawA: string, rawB: string): boolean {
  const a = stripMathDelimiters(rawA);
  const b = stripMathDelimiters(rawB);
  if (!a || !b) return false;
  if (a.toLowerCase() === b.toLowerCase()) return true;

  try {
    const astA = parseLatex(a);
    const astB = parseLatex(b);
    if (astA == null || astB == null) return false;
    const vars = new Set<string>();
    if (!collectVariables(astA, vars) || !collectVariables(astB, vars)) {
      return false;
    }

    if (vars.size === 0) {
      const va = evalMathJson(astA, {});
      const vb = evalMathJson(astB, {});
      return numbersClose(va, vb, 1e-9);
    }

    const varList = Array.from(vars).sort();
    let matchedSamples = 0;
    for (let s = 0; s < SAMPLE_BASES.length; s++) {
      const env: Record<string, number> = {};
      varList.forEach((name, idx) => {
        env[name] = SAMPLE_BASES[(s + idx * 2) % SAMPLE_BASES.length] + idx * 0.137;
      });
      const va = evalMathJson(astA, env);
      const vb = evalMathJson(astB, env);
      if (!Number.isFinite(va) || !Number.isFinite(vb)) {
        continue;
      }
      if (!numbersClose(va, vb, 1e-8)) {
        return false;
      }
      matchedSamples += 1;
    }
    return matchedSamples >= 4;
  } catch {
    return false;
  }
}

/**
 * 同步符号等价判分（当解析器已预热时生效；未预热时安全退回 false，不阻塞主线程）。
 */
export function areMathExpressionsEquivalentSync(a: string, b: string): boolean {
  if (!cachedParseLatex || !looksLikeMathExpressionPair(a, b)) {
    return false;
  }
  return evaluateEquivalence(cachedParseLatex, a, b);
}

/**
 * 异步符号等价判分（自动按需加载 CortexJS LaTeX 语法解析器）。
 */
export async function areMathExpressionsEquivalent(a: string, b: string): Promise<boolean> {
  if (!looksLikeMathExpressionPair(a, b)) {
    return a.trim().toLowerCase() === b.trim().toLowerCase();
  }
  const parser = await preloadMathEngine();
  if (!parser) {
    return a.trim().toLowerCase() === b.trim().toLowerCase();
  }
  return evaluateEquivalence(parser, a, b);
}
