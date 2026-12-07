import { type ReactNode } from 'react';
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
  return (
    <DialogPrimitive.Root open={open} onOpenChange={(nextOpen) => !nextOpen && onClose()}>
      <DialogPrimitive.Portal>
        <DialogPrimitive.Overlay className="fixed inset-0 z-50 bg-black/40 backdrop-blur-[2px] data-[state=open]:animate-fade-in data-[state=closed]:animate-fade-out" />
        <DialogPrimitive.Content
          aria-describedby={undefined}
          className={cn(
            'fixed left-1/2 top-1/2 z-50 max-h-[90vh] w-[calc(100%-2rem)] -translate-x-1/2 -translate-y-1/2 overflow-hidden rounded-card border border-gray-200 bg-white shadow-popover outline-none dark:border-gray-800 dark:bg-[#161619]',
            'data-[state=open]:animate-slide-in-bottom data-[state=closed]:animate-fade-out',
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
          <div className="max-h-[calc(90vh-69px)] overflow-y-auto p-6">{children}</div>
        </DialogPrimitive.Content>
      </DialogPrimitive.Portal>
    </DialogPrimitive.Root>
  );
}

export default Dialog;
