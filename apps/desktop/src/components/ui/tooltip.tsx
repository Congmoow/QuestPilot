import * as React from 'react';
import * as TooltipPrimitive from '@radix-ui/react-tooltip';
import { cn } from '../../lib/utils';

const TooltipProvider = TooltipPrimitive.Provider;
const Tooltip = TooltipPrimitive.Root;

const KEYBOARD_NAV_KEYS = new Set(['Tab', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight']);
let hadKeyboardNav = false;
let keyboardTrackerInstalled = false;

function ensureKeyboardNavTracker() {
  if (keyboardTrackerInstalled || typeof window === 'undefined') return;
  keyboardTrackerInstalled = true;

  window.addEventListener(
    'keydown',
    (event) => {
      if (KEYBOARD_NAV_KEYS.has(event.key)) {
        hadKeyboardNav = true;
      } else if (event.key === 'Escape') {
        hadKeyboardNav = false;
      }
    },
    true,
  );

  const resetPointer = () => {
    hadKeyboardNav = false;
  };
  window.addEventListener('pointerdown', resetPointer, true);
  window.addEventListener('mousedown', resetPointer, true);
}

const TooltipTrigger = React.forwardRef<
  React.ElementRef<typeof TooltipPrimitive.Trigger>,
  React.ComponentPropsWithoutRef<typeof TooltipPrimitive.Trigger>
>(({ onFocus, ...props }, ref) => {
  React.useEffect(() => {
    ensureKeyboardNavTracker();
  }, []);

  return (
    <TooltipPrimitive.Trigger
      ref={ref}
      onFocus={(event) => {
        onFocus?.(event);
        // 阻止弹窗打开/关闭自动聚焦（onOpenAutoFocus / onCloseAutoFocus）等程序化焦点触发 Tooltip 常驻滞留；
        // 仅允许真实键盘导航（Tab/方向键）产生的 :focus-visible 展开 Tooltip（鼠标悬停不受影响）
        if (!hadKeyboardNav || !event.currentTarget.matches(':focus-visible')) {
          event.preventDefault();
        }
      }}
      {...props}
    />
  );
});
TooltipTrigger.displayName = TooltipPrimitive.Trigger.displayName;

const TooltipContent = React.forwardRef<
  React.ElementRef<typeof TooltipPrimitive.Content>,
  React.ComponentPropsWithoutRef<typeof TooltipPrimitive.Content>
>(({ className, sideOffset = 6, ...props }, ref) => (
  <TooltipPrimitive.Portal>
    <TooltipPrimitive.Content
      ref={ref}
      sideOffset={sideOffset}
      className={cn(
        'z-50 overflow-hidden rounded-lg bg-gray-900 px-2.5 py-1 text-xs font-medium text-white shadow-lg dark:bg-gray-700',
        'animate-slide-in-bottom',
        className,
      )}
      {...props}
    />
  </TooltipPrimitive.Portal>
));
TooltipContent.displayName = TooltipPrimitive.Content.displayName;

export { TooltipProvider, Tooltip, TooltipTrigger, TooltipContent };
