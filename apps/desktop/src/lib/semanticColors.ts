/**
 * 全站统一的非黑白语义色与数据图表色板。
 * 保持极简克制的编辑风饱和度；正确率曲线与渐变区域仅使用红（低）和绿（高）两色。
 */

export type AccuracyLevel = 'high' | 'low';

export const ACCURACY_LOW_THRESHOLD = 60;
export const ACCURACY_HIGH_THRESHOLD = 70;
export const ACCURACY_MID_CUTOFF = 65;

export const SEMANTIC_CHART_COLORS = {
  light: {
    high: '#10B981', // 与每日答对 / 平均正确率 emerald 色系对齐
    medium: '#D97706', // 与 FSRS 今日到期 amber 色系对齐
    low: '#EF4444', // 与待复错题 red 色系对齐
    rose: '#F43F5E', // 与每日答错 rose 色系对齐（填空题）
    slate: '#2563EB', // 与 FSRS / BKT / 题库对比主蓝对齐
    slateSoft: '#60A5FA', // 主蓝同色系浅阶
    neutral: '#64748B', // 冷调中性灰（简答题，浅底高对比）
  },
  dark: {
    high: '#34D399', // 与暗色 emerald-400 对齐
    medium: '#F59E0B', // 与暗色 amber-500 对齐
    low: '#F87171', // 与暗色 red-400 对齐
    rose: '#FB7185', // 与暗色每日答错 rose-400 对齐（填空题）
    slate: '#38BDF8', // 与暗色 sky-400 主蓝对齐
    slateSoft: '#60A5FA', // 与暗色 blue-400 对齐
    neutral: '#94A3B8', // 暗色冷调中性灰（深底清晰可读）
  },
} as const;

// 题型分布色板（按 single / multiple / boolean / fill / short 顺序）
// 严格复用其他图表既有蓝、绿、琥珀、玫红与中性灰，与全页视觉统一
export const TYPE_CHART_COLORS = [
  SEMANTIC_CHART_COLORS.light.slate,
  SEMANTIC_CHART_COLORS.light.high,
  SEMANTIC_CHART_COLORS.light.medium,
  SEMANTIC_CHART_COLORS.light.rose,
  SEMANTIC_CHART_COLORS.light.neutral,
];

export const TYPE_CHART_COLORS_DARK = [
  SEMANTIC_CHART_COLORS.dark.slate,
  SEMANTIC_CHART_COLORS.dark.high,
  SEMANTIC_CHART_COLORS.dark.medium,
  SEMANTIC_CHART_COLORS.dark.rose,
  SEMANTIC_CHART_COLORS.dark.neutral,
];

const clampAccuracy = (value: number): number => {
  if (!Number.isFinite(value)) return 0;
  return Math.max(0, Math.min(100, value));
};

const parseHex = (hex: string): [number, number, number] => {
  const clean = hex.replace('#', '');
  return [
    parseInt(clean.slice(0, 2), 16),
    parseInt(clean.slice(2, 4), 16),
    parseInt(clean.slice(4, 6), 16),
  ];
};

const toHex = (r: number, g: number, b: number): string =>
  `#${[r, g, b]
    .map((n) =>
      Math.max(0, Math.min(255, Math.round(n)))
        .toString(16)
        .padStart(2, '0'),
    )
    .join('')
    .toUpperCase()}`;

const mixHex = (from: string, to: string, ratio: number): string => {
  const t = Math.max(0, Math.min(1, ratio));
  const [r1, g1, b1] = parseHex(from);
  const [r2, g2, b2] = parseHex(to);
  return toHex(r1 + (r2 - r1) * t, g1 + (g2 - g1) * t, b1 + (b2 - b1) * t);
};

export const getAccuracyLevel = (accuracy: number): AccuracyLevel => {
  return clampAccuracy(accuracy) >= ACCURACY_MID_CUTOFF ? 'high' : 'low';
};

export const getAccuracyChartColor = (accuracy: number, isDark: boolean): string => {
  const palette = isDark ? SEMANTIC_CHART_COLORS.dark : SEMANTIC_CHART_COLORS.light;
  return palette[getAccuracyLevel(accuracy)];
};

/**
 * 仅使用红/绿双色映射正确率：
 * <= 60% 为红，>= 70% 为绿，60%–70% 区间由红向绿直接平滑过渡。
 */
export const interpolateAccuracyColor = (accuracy: number, isDark: boolean): string => {
  const value = clampAccuracy(accuracy);
  const palette = isDark ? SEMANTIC_CHART_COLORS.dark : SEMANTIC_CHART_COLORS.light;

  if (value <= ACCURACY_LOW_THRESHOLD) return palette.low;
  if (value >= ACCURACY_HIGH_THRESHOLD) return palette.high;
  return mixHex(
    palette.low,
    palette.high,
    (value - ACCURACY_LOW_THRESHOLD) / (ACCURACY_HIGH_THRESHOLD - ACCURACY_LOW_THRESHOLD),
  );
};

export type AccuracyGradientStop = {
  offset: string;
  color: string;
};

/**
 * 为 Recharts Area 折线生成按纵轴数值精确映射的 SVG linearGradient 节点（仅红/绿两色）。
 * SVG objectBoundingBox 的 y=0% 对应数据最大值，y=100% 对应数据最小值。
 */
export const buildAccuracyStrokeStops = (
  values: number[],
  isDark: boolean,
): AccuracyGradientStop[] => {
  const valid = values.filter((v) => Number.isFinite(v)).map(clampAccuracy);
  if (valid.length === 0) {
    return [{ offset: '0%', color: getAccuracyChartColor(0, isDark) }];
  }

  const max = Math.max(...valid);
  const min = Math.min(...valid);
  const span = max - min;
  if (span < 0.5) {
    const solid = interpolateAccuracyColor(max, isDark);
    return [
      { offset: '0%', color: solid },
      { offset: '100%', color: solid },
    ];
  }

  const anchors = [ACCURACY_HIGH_THRESHOLD, ACCURACY_LOW_THRESHOLD].filter(
    (anchor) => anchor < max && anchor > min,
  );
  const points = [max, ...anchors, min];

  return points.map((value) => ({
    offset: `${(((max - value) / span) * 100).toFixed(2)}%`,
    color: interpolateAccuracyColor(value, isDark),
  }));
};

/**
 * 为 Recharts Area 下方渐变填充生成按横轴各练习点精确映射的红/绿双色水平色标。
 * 跨越 60% / 70% 阈值区间时自动插入边界锚点，保证高区间纯绿、低区间纯红。
 */
export const buildAccuracyHorizontalStops = (
  values: number[],
  isDark: boolean,
): AccuracyGradientStop[] => {
  const valid = values.filter((v) => Number.isFinite(v)).map(clampAccuracy);
  if (valid.length === 0) {
    const color = getAccuracyChartColor(0, isDark);
    return [
      { offset: '0%', color },
      { offset: '100%', color },
    ];
  }
  if (valid.length === 1) {
    const color = interpolateAccuracyColor(valid[0], isDark);
    return [
      { offset: '0%', color },
      { offset: '100%', color },
    ];
  }

  const stops: AccuracyGradientStop[] = [];
  const lastIndex = valid.length - 1;
  const ascendingAnchors = [ACCURACY_LOW_THRESHOLD, ACCURACY_HIGH_THRESHOLD];
  const descendingAnchors = [ACCURACY_HIGH_THRESHOLD, ACCURACY_LOW_THRESHOLD];

  for (let i = 0; i < lastIndex; i++) {
    const v0 = valid[i];
    const v1 = valid[i + 1];
    const x0 = i / lastIndex;
    const x1 = (i + 1) / lastIndex;

    stops.push({
      offset: `${(x0 * 100).toFixed(2)}%`,
      color: interpolateAccuracyColor(v0, isDark),
    });

    if (v1 > v0) {
      for (const anchor of ascendingAnchors) {
        if (anchor > v0 && anchor < v1) {
          const x = x0 + ((anchor - v0) / (v1 - v0)) * (x1 - x0);
          stops.push({
            offset: `${(x * 100).toFixed(2)}%`,
            color: interpolateAccuracyColor(anchor, isDark),
          });
        }
      }
    } else if (v1 < v0) {
      for (const anchor of descendingAnchors) {
        if (anchor < v0 && anchor > v1) {
          const x = x0 + ((anchor - v0) / (v1 - v0)) * (x1 - x0);
          stops.push({
            offset: `${(x * 100).toFixed(2)}%`,
            color: interpolateAccuracyColor(anchor, isDark),
          });
        }
      }
    }
  }

  stops.push({
    offset: '100.00%',
    color: interpolateAccuracyColor(valid[lastIndex], isDark),
  });

  return stops;
};
