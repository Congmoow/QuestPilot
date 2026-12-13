import { useEffect, useRef } from 'react';
import type * as EChartsCore from 'echarts/core';
import type { EChartsCoreOption } from 'echarts/core';

type EChartsModule = typeof EChartsCore;
type EChartsInstance = ReturnType<EChartsModule['init']>;

let echartsReadyPromise: Promise<EChartsModule> | null = null;

/**
 * 按需加载并注册 Apache ECharts 6 核心组件，保持首屏 JS 体积轻量（< 250 KB gzip）。
 */
async function loadECharts(): Promise<EChartsModule> {
  if (!echartsReadyPromise) {
    echartsReadyPromise = Promise.all([
      import('echarts/core'),
      import('echarts/charts'),
      import('echarts/components'),
      import('echarts/renderers'),
    ]).then(([echarts, charts, components, renderers]) => {
      echarts.use([
        charts.LineChart,
        charts.PieChart,
        charts.BarChart,
        charts.HeatmapChart,
        charts.RadarChart,
        components.CalendarComponent,
        components.GridComponent,
        components.LegendComponent,
        components.TooltipComponent,
        components.VisualMapComponent,
        renderers.CanvasRenderer,
      ]);
      return echarts;
    });
  }
  return echartsReadyPromise;
}

interface EChartsCanvasProps {
  option: EChartsCoreOption;
  className?: string;
  height?: number;
  ariaLabel?: string;
  onElementClick?: (dataIndex: number) => void;
}

export function EChartsCanvas({
  option,
  className = 'w-full',
  height = 240,
  ariaLabel,
  onElementClick,
}: EChartsCanvasProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const instanceRef = useRef<EChartsInstance | null>(null);
  const optionRef = useRef(option);
  const onClickRef = useRef(onElementClick);

  useEffect(() => {
    onClickRef.current = onElementClick;
  }, [onElementClick]);

  useEffect(() => {
    optionRef.current = option;
    if (instanceRef.current) {
      instanceRef.current.setOption(option, { notMerge: true });
    }
  }, [option]);

  useEffect(() => {
    let disposed = false;
    let resizeObserver: ResizeObserver | null = null;

    void loadECharts().then((echarts) => {
      if (disposed || !containerRef.current) return;
      const chart = echarts.init(containerRef.current, undefined, { renderer: 'canvas' });
      instanceRef.current = chart;
      chart.setOption(optionRef.current, { notMerge: true });
      chart.on('click', (params: { dataIndex?: number }) => {
        if (typeof params.dataIndex === 'number') {
          onClickRef.current?.(params.dataIndex);
        }
      });

      if (typeof ResizeObserver !== 'undefined') {
        resizeObserver = new ResizeObserver(() => {
          chart.resize();
        });
        resizeObserver.observe(containerRef.current);
      }
    });

    return () => {
      disposed = true;
      resizeObserver?.disconnect();
      if (instanceRef.current) {
        instanceRef.current.dispose();
        instanceRef.current = null;
      }
    };
  }, []);

  return (
    <div
      ref={containerRef}
      role="img"
      aria-label={ariaLabel}
      className={className}
      style={{ height }}
    />
  );
}

export default EChartsCanvas;
