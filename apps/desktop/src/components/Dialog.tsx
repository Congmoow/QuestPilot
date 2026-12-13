import { useRef, type ReactNode } from 'react';
import * as DialogPrimitive from '@radix-ui/react-dialog';
import { X } from 'lucide-react';
import { cn } from '../lib/utils';
import { IconButton } from './ui';

export type DialogProps = {
  open: boolean;
  onClose: () => void;
  title: ReactNode;
  children?: ReactNode;
  className?: string;
  size?: 'sm' | 'md' | 'lg' | 'xl';
};

const sizeClasses = {
  sm: 'max-w-sm',
  md: 'max-w-md',
  lg: 'max-w-2xl',
  xl: 'max-w-4xl',
};

export function Dialog({ open, onClose, title, children, className, size = 'md' }: DialogProps) {
  const contentRef = useRef<HTMLDivElement>(null);
  const bodyRef = useRef<HTMLDivElement>(null);

  return (
    <DialogPrimitive.Root open={open} onOpenChange={(nextOpen) => !nextOpen && onClose()}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className="fixed inset-0 z-50 bg-black/40 backdrop-blur-[2px] data-[state=open]:animate-fade-in data-[state=closed]:animate-fade-out" />
        <DialogPrimitive.Content
          ref={contentRef}
          tabIndex={-1}
          aria-describedby={undefined}
          onOpenAutoFocus={(event) => {
            // 避免打开弹窗时默认把焦点落到右上角“关闭弹窗”按钮上；
            // 若正文已有显式 autoFocus 元素（如输入框）则保留其焦点，否则聚焦弹窗容器本身
            if (bodyRef.current?.contains(document.activeElement)) {
              event.preventDefault();
              return;
            }
            event.preventDefault();
            contentRef.current?.focus({ preventScroll: true });
          }}
          className={cn(
            'fixed left-1/2 top-1/2 z-50 max-h-[90vh] w-[calc(100%-2rem)] -translate-x-1/2 -translate-y-1/2 overflow-hidden rounded-card border border-gray-200 bg-white shadow-popover outline-none dark:border-gray-800 dark:bg-[#161616]',
            'data-[state=open]:animate-dialog-in data-[state=closed]:animate-dialog-out',
            sizeClasses[size] || sizeClasses.md,
            className,
          )}
        >
          <div className="flex items-center justify-between border-b border-gray-200/80 px-6 py-4 dark:border-gray-800">
            <DialogPrimitive.Title className="text-base font-semibold text-gray-900 dark:text-gray-100">
              {title}
            </DialogPrimitive.Title>
            <IconButton label="关闭弹窗" icon={X} variant="ghost" onClick={onClose} />
          </div>
          <div ref={bodyRef} className="max-h-[calc(90vh-69px)] overflow-y-auto p-6">
            {children}
          </div>
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}

export default Dialog;
