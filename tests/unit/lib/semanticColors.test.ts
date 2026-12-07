import { describe, expect, it } from 'vitest';
import {
  SEMANTIC_CHART_COLORS,
  TYPE_CHART_COLORS,
  TYPE_CHART_COLORS_DARK,
  buildAccuracyHorizontalStops,
  buildAccuracyStrokeStops,
  getAccuracyChartColor,
  getAccuracyLevel,
  getAccuracyTextClass,
  interpolateAccuracyColor,
} from '../../../src/lib/semanticColors';

describe('semanticColors', () => {
  it('classifies accuracy into low / medium / high tiers', () => {
    expect(getAccuracyLevel(0)).toBe('low');
    expect(getAccuracyLevel(59)).toBe('low');
    expect(getAccuracyLevel(60)).toBe('medium');
    expect(getAccuracyLevel(79)).toBe('medium');
    expect(getAccuracyLevel(80)).toBe('high');
    expect(getAccuracyLevel(100)).toBe('high');
  });

  it('maps low accuracy to red, medium to amber, and high to green text classes', () => {
    expect(getAccuracyTextClass(45)).toContain('text-red-');
    expect(getAccuracyTextClass(72)).toContain('text-amber-');
    expect(getAccuracyTextClass(88)).toContain('text-green-');
  });

  it('returns theme-aware chart colors for accuracy tiers', () => {
    expect(getAccuracyChartColor(40, false)).toBe(SEMANTIC_CHART_COLORS.light.low);
    expect(getAccuracyChartColor(70, false)).toBe(SEMANTIC_CHART_COLORS.light.medium);
    expect(getAccuracyChartColor(90, false)).toBe(SEMANTIC_CHART_COLORS.light.high);
    expect(getAccuracyChartColor(40, true)).toBe(SEMANTIC_CHART_COLORS.dark.low);
    expect(getAccuracyChartColor(90, true)).toBe(SEMANTIC_CHART_COLORS.dark.high);
  });

  it('interpolates red below 55%, amber at 68%, and green at 80%+', () => {
    expect(interpolateAccuracyColor(30, false)).toBe(SEMANTIC_CHART_COLORS.light.low);
    expect(interpolateAccuracyColor(55, false)).toBe(SEMANTIC_CHART_COLORS.light.low);
    expect(interpolateAccuracyColor(68, false)).toBe(SEMANTIC_CHART_COLORS.light.medium);
    expect(interpolateAccuracyColor(80, false)).toBe(SEMANTIC_CHART_COLORS.light.high);
    expect(interpolateAccuracyColor(98, false)).toBe(SEMANTIC_CHART_COLORS.light.high);
  });

  it('builds exact vertical SVG gradient stops for spanning, all-high, all-low, and flat series', () => {
    const spanning = buildAccuracyStrokeStops([40, 70, 90], false);
    expect(spanning[0]).toEqual({ offset: '0.00%', color: SEMANTIC_CHART_COLORS.light.high });
    expect(spanning[spanning.length - 1]).toEqual({
      offset: '100.00%',
      color: SEMANTIC_CHART_COLORS.light.low,
    });
    expect(spanning.some((s) => s.color === SEMANTIC_CHART_COLORS.light.medium)).toBe(true);

    const allHigh = buildAccuracyStrokeStops([82, 90, 96], true);
    expect(allHigh).toEqual([
      { offset: '0.00%', color: SEMANTIC_CHART_COLORS.dark.high },
      { offset: '100.00%', color: SEMANTIC_CHART_COLORS.dark.high },
    ]);

    const allLow = buildAccuracyStrokeStops([20, 40, 50], false);
    expect(allLow).toEqual([
      { offset: '0.00%', color: SEMANTIC_CHART_COLORS.light.low },
      { offset: '100.00%', color: SEMANTIC_CHART_COLORS.light.low },
    ]);

    const flat = buildAccuracyStrokeStops([75, 75], false);
    expect(flat).toHaveLength(2);
    expect(flat[0].color).toBe(flat[1].color);
  });

  it('builds horizontal area stops with intermediate anchors across rising and falling segments', () => {
    const riseAndFall = buildAccuracyHorizontalStops([40, 90, 45], false);
    expect(riseAndFall[0]).toEqual({ offset: '0.00%', color: SEMANTIC_CHART_COLORS.light.low });
    expect(riseAndFall[riseAndFall.length - 1]).toEqual({
      offset: '100.00%',
      color: SEMANTIC_CHART_COLORS.light.low,
    });
    expect(
      riseAndFall.some(
        (s) => s.offset === '50.00%' && s.color === SEMANTIC_CHART_COLORS.light.high,
      ),
    ).toBe(true);
    expect(riseAndFall.filter((s) => s.color === SEMANTIC_CHART_COLORS.light.medium).length).toBe(
      2,
    );

    const single = buildAccuracyHorizontalStops([88], true);
    expect(single).toEqual([
      { offset: '0%', color: SEMANTIC_CHART_COLORS.dark.high },
      { offset: '100%', color: SEMANTIC_CHART_COLORS.dark.high },
    ]);
  });

  it('exports 5 coordinated type chart colors for both themes', () => {
    expect(TYPE_CHART_COLORS).toHaveLength(5);
    expect(TYPE_CHART_COLORS_DARK).toHaveLength(5);
  });
});
