import React, {
  useMemo,
  useState,
  type ChangeEvent,
  type ChangeEventHandler,
  type InputHTMLAttributes,
  type KeyboardEventHandler,
  type ReactNode,
  type SelectHTMLAttributes,
  type TextareaHTMLAttributes,
} from 'react';
import * as DropdownMenuPrimitive from '@radix-ui/react-dropdown-menu';
import { Check, ChevronDown, Eye, EyeOff, Search, X } from 'lucide-react';
import { cn } from '../../lib/utils';

type FieldProps = {
  label?: ReactNode;
  htmlFor?: string;
  required?: boolean;
  hint?: ReactNode;
  error?: ReactNode;
  children?: ReactNode;
  className?: string;
};

export function Field({
  label,
  htmlFor,
  required = false,
  hint,
  error,
  children,
  className,
}: FieldProps) {
  return (
    <div className={cn('space-y-2', className)}>
      {label && (
        <label
          htmlFor={htmlFor}
          className="block text-sm font-semibold text-gray-700 dark:text-gray-200"
        >
          {label}
          {required && <span className="ml-1 text-danger">*</span>}
        </label>
      )}
      {children}
      {hint && !error && (
        <p className="text-xs leading-5 text-gray-500 dark:text-gray-400">{hint}</p>
      )}
      {error && <p className="text-xs leading-5 text-danger">{error}</p>}
    </div>
  );
}

export function TextInput({
  className,
  error,
  ...props
}: InputHTMLAttributes<HTMLInputElement> & { className?: string; error?: ReactNode | boolean }) {
  return (
    <input
      className={cn(
        'ui-control w-full px-4 text-sm placeholder:text-gray-400 disabled:cursor-not-allowed disabled:bg-gray-100 disabled:text-gray-500 disabled:opacity-75 dark:placeholder:text-gray-500 dark:disabled:bg-gray-800/60 dark:disabled:text-gray-400',
        error && 'border-danger focus:border-danger focus:shadow-[0_0_0_4px_rgba(179,66,66,0.14)]',
        className,
      )}
      {...props}
    />
  );
}

export function TextareaInput({
  className,
  error,
  rows = 4,
  ...props
}: TextareaHTMLAttributes<HTMLTextAreaElement> & {
  className?: string;
  error?: ReactNode | boolean;
}) {
  return (
    <textarea
      rows={rows}
      className={cn(
        'ui-control w-full resize-y px-4 py-3 text-sm leading-6 placeholder:text-gray-400 disabled:cursor-not-allowed disabled:bg-gray-100 disabled:text-gray-500 disabled:opacity-75 dark:placeholder:text-gray-500 dark:disabled:bg-gray-800/60 dark:disabled:text-gray-400',
        error && 'border-danger focus:border-danger focus:shadow-[0_0_0_4px_rgba(179,66,66,0.14)]',
        className,
      )}
      {...props}
    />
  );
}

type ParsedSelectOption = {
  value: string;
  label: string;
  disabled: boolean;
};

const extractText = (node: ReactNode): string => {
  if (typeof node === 'string' || typeof node === 'number') return String(node);
  if (Array.isArray(node)) return node.map(extractText).join('');
  if (React.isValidElement<{ children?: ReactNode }>(node)) {
    return extractText(node.props.children);
  }
  return '';
};

const collectSelectOptions = (
  nodes: ReactNode,
  out: ParsedSelectOption[] = [],
): ParsedSelectOption[] => {
  React.Children.forEach(nodes, (child) => {
    if (!React.isValidElement(child)) return;
    if (child.type === React.Fragment) {
      collectSelectOptions((child.props as { children?: ReactNode }).children, out);
      return;
    }
    if (child.type === 'option') {
      const optionProps = child.props as {
        value?: string | number;
        disabled?: boolean;
        children?: ReactNode;
      };
      const label = extractText(optionProps.children);
      const value = optionProps.value !== undefined ? String(optionProps.value) : label;
      out.push({ value, label, disabled: Boolean(optionProps.disabled) });
      return;
    }
    const nested = (child.props as { children?: ReactNode })?.children;
    if (nested) collectSelectOptions(nested, out);
  });
  return out;
};

export function SelectInput({
  className,
  children,
  value,
  defaultValue,
  onChange,
  disabled,
  id,
  name,
  'aria-label': ariaLabel,
  'aria-labelledby': ariaLabelledBy,
}: SelectHTMLAttributes<HTMLSelectElement> & { className?: string; children?: ReactNode }) {
  const [open, setOpen] = useState(false);
  const options = useMemo(() => collectSelectOptions(children), [children]);
  const currentValue = value !== undefined ? String(value) : String(defaultValue ?? '');
  const selectedOption = options.find((opt) => opt.value === currentValue) ?? options[0] ?? null;

  const handleSelect = (nextValue: string) => {
    setOpen(false);
    if (!onChange) return;
    const syntheticEvent = {
      target: { value: nextValue, name: name ?? '' },
      currentTarget: { value: nextValue, name: name ?? '' },
    } as ChangeEvent<HTMLSelectElement>;
    onChange(syntheticEvent);
  };

  return (
    <DropdownMenuPrimitive.Root open={open} onOpenChange={setOpen}>
      <DropdownMenuPrimitive.Trigger asChild disabled={disabled}>
        <button
          id={id}
          type="button"
          role="combobox"
          aria-expanded={open}
          aria-label={ariaLabel}
          aria-labelledby={ariaLabelledBy}
          disabled={disabled}
          className={cn(
            'ui-control inline-flex w-full items-center justify-between gap-2 px-3.5 text-left text-sm disabled:cursor-not-allowed disabled:bg-gray-100 disabled:text-gray-500 disabled:opacity-75 dark:disabled:bg-gray-800/60 dark:disabled:text-gray-400',
            selectedOption &&
              selectedOption.value === '' &&
              selectedOption.label.startsWith('请') &&
              'text-gray-400 dark:text-gray-500',
            className,
          )}
        >
          <span className="min-w-0 flex-1 truncate">{selectedOption?.label ?? ''}</span>
          <ChevronDown
            size={15}
            strokeWidth={1.8}
            className={cn(
              'shrink-0 text-gray-400 transition-transform duration-150',
              open && 'rotate-180 text-gray-700 dark:text-gray-200',
            )}
          />
        </button>
      </DropdownMenuPrimitive.Trigger>

      <DropdownMenuPrimitive.Portal>
        <DropdownMenuPrimitive.Content
          align="start"
          sideOffset={6}
          collisionPadding={12}
          style={{ minWidth: 'var(--radix-dropdown-menu-trigger-width)' }}
          className={cn(
            'z-[60] max-h-64 max-w-[min(90vw,360px)] overflow-y-auto rounded-xl border border-gray-200 bg-white p-1 shadow-popover outline-none dark:border-[#2e2e2e] dark:bg-[#1a1a1a]',
            'data-[state=open]:animate-fade-in data-[state=closed]:animate-fade-out',
          )}
        >
          {options.length === 0 ? (
            <div className="px-3 py-2 text-xs text-gray-400">暂无选项</div>
          ) : (
            options.map((opt, idx) => {
              const isSelected = opt.value === currentValue;
              return (
                <DropdownMenuPrimitive.Item
                  key={`${opt.value}-${idx}`}
                  disabled={opt.disabled}
                  onSelect={() => handleSelect(opt.value)}
                  className={cn(
                    'flex cursor-pointer select-none items-center justify-between gap-2.5 rounded-lg px-2.5 py-2 text-[13px] outline-none transition-colors',
                    isSelected
                      ? 'bg-[#eaeaea] font-medium text-gray-900 dark:bg-[#2a2a2a] dark:text-gray-100'
                      : 'text-gray-700 focus:bg-black/[0.045] focus:text-gray-900 dark:text-gray-300 dark:focus:bg-white/[0.06] dark:focus:text-gray-100',
                    opt.disabled && 'pointer-events-none opacity-45',
                  )}
                >
                  <span className="min-w-0 flex-1 break-words">{opt.label}</span>
                  {isSelected && (
                    <Check
                      size={14}
                      strokeWidth={2}
                      className="shrink-0 text-gray-900 dark:text-gray-100"
                    />
                  )}
                </DropdownMenuPrimitive.Item>
              );
            })
          )}
        </DropdownMenuPrimitive.Content>
      </DropdownMenuPrimitive.Portal>
    </DropdownMenuPrimitive.Root>
  );
}

export function PasswordInput({
  show,
  onToggleShow,
  className,
  ...props
}: InputHTMLAttributes<HTMLInputElement> & {
  show: boolean;
  onToggleShow: () => void;
  className?: string;
}) {
  const hasValue = typeof props.value === 'string' ? props.value.length > 0 : Boolean(props.value);

  return (
    <div className="relative">
      <input
        type={show && hasValue ? 'text' : 'password'}
        className={cn(
          'ui-control w-full px-4 text-sm placeholder:text-gray-400',
          hasValue && 'pr-12',
          className,
        )}
        {...props}
      />
      {hasValue && (
        <button
          type="button"
          onClick={onToggleShow}
          aria-label={show ? '隐藏 API Key' : '显示 API Key'}
          title={show ? '隐藏 API Key' : '显示 API Key'}
          className="absolute right-3 top-1/2 inline-flex size-8 -translate-y-1/2 items-center justify-center rounded-lg text-gray-400 transition-colors hover:bg-gray-100 hover:text-gray-700 dark:hover:bg-gray-700 dark:hover:text-gray-200"
        >
          {show ? <EyeOff size={17} /> : <Eye size={17} />}
        </button>
      )}
    </div>
  );
}

export function SearchInput({
  value,
  onChange,
  onClear,
  onEnter,
  placeholder = '搜索',
  className,
}: {
  value: string;
  onChange: ChangeEventHandler<HTMLInputElement>;
  onClear?: () => void;
  onEnter?: KeyboardEventHandler<HTMLInputElement>;
  placeholder?: string;
  className?: string;
}) {
  return (
    <div className={cn('relative', className)}>
      <Search
        size={18}
        className="pointer-events-none absolute left-4 top-1/2 -translate-y-1/2 text-gray-400"
      />
      <input
        value={value}
        onChange={onChange}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && onEnter) onEnter(e);
        }}
        placeholder={placeholder}
        className="ui-control w-full px-11 text-sm placeholder:text-gray-400"
      />
      {value && onClear && (
        <button
          type="button"
          onClick={onClear}
          aria-label="清空搜索"
          title="清空搜索"
          className="absolute right-3 top-1/2 inline-flex size-8 -translate-y-1/2 items-center justify-center rounded-lg text-gray-400 transition-colors hover:bg-gray-100 hover:text-gray-700 dark:hover:bg-gray-700 dark:hover:text-gray-200"
        >
          <X size={16} />
        </button>
      )}
    </div>
  );
}
