import { useContext, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { useVirtualizer } from '@tanstack/react-virtual';
import { ScrollContainerContext } from '../../components/Layout';

type VirtualStackProps<T> = {
  items: readonly T[];
  getItemKey: (item: T, index: number) => string | number;
  estimateSize?: number;
  gap?: number;
  overscan?: number;
  renderItem: (item: T, index: number) => ReactNode;
};

/**
 * 复用外层工作区主滚动容器的动态高度虚拟列表（基于 `@tanstack/react-virtual`），
 * 避免嵌套双滚动条并支持展开答案/解析时的自适应重测。
 */
export function VirtualStack<T>({
  items,
  getItemKey,
  estimateSize = 240,
  gap = 16,
  overscan = 5,
  renderItem,
}: VirtualStackProps<T>) {
  'use no memo';
  const scrollContainerRef = useContext(ScrollContainerContext);
  const listRef = useRef<HTMLDivElement | null>(null);
  const [scrollMargin, setScrollMargin] = useState(0);

  useLayoutEffect(() => {
    const updateMargin = () => {
      const listEl = listRef.current;
      const scrollEl = scrollContainerRef.current;
      if (!listEl || !scrollEl) return;
      const offset =
        listEl.getBoundingClientRect().top -
        scrollEl.getBoundingClientRect().top +
        scrollEl.scrollTop;
      setScrollMargin(Math.max(0, Math.round(offset)));
    };

    updateMargin();
    window.addEventListener('resize', updateMargin);
    return () => window.removeEventListener('resize', updateMargin);
  }, [scrollContainerRef, items.length]);

  // oxlint-disable-next-line react/incompatible-library
  const virtualizer = useVirtualizer({
    count: items.length,
    getScrollElement: () => scrollContainerRef.current,
    estimateSize: () => estimateSize,
    getItemKey: (index) => getItemKey(items[index], index),
    gap,
    overscan,
    scrollMargin,
    initialRect: { width: 960, height: 800 },
  });

  const virtualItems = virtualizer.getVirtualItems();

  return (
    <div
      ref={listRef}
      style={{
        height: `${virtualizer.getTotalSize()}px`,
        position: 'relative',
        width: '100%',
      }}
    >
      {virtualItems.map((virtualRow) => {
        const item = items[virtualRow.index];
        return (
          <div
            key={virtualRow.key}
            data-index={virtualRow.index}
            ref={virtualizer.measureElement}
            style={{
              position: 'absolute',
              top: 0,
              left: 0,
              width: '100%',
              transform: `translateY(${virtualRow.start - virtualizer.options.scrollMargin}px)`,
            }}
          >
            {renderItem(item, virtualRow.index)}
          </div>
        );
      })}
    </div>
  );
}
