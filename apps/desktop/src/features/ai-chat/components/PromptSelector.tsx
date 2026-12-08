import type { RefObject } from 'react';
import { ChevronDown } from 'lucide-react';
import { cn } from '../../../lib/utils';
import type { Prompt } from '../../../api';

type PromptSelectorProps = {
  panelRef: RefObject<HTMLDivElement | null>;
  prompts: Prompt[];
  selectedPrompt: Prompt | null;
  showDropdown: boolean;
  onToggle: () => void;
  onSelect: (prompt: Prompt) => void;
};

const PromptSelector = ({
  panelRef,
  prompts,
  selectedPrompt,
  showDropdown,
  onToggle,
  onSelect,
}: PromptSelectorProps) => (
  <div className="relative" ref={panelRef}>
    <button
      type="button"
      onClick={onToggle}
      className="inline-flex h-9 items-center gap-2 rounded-control border border-gray-200 bg-white px-3.5 text-xs font-medium text-gray-700 transition-colors hover:border-gray-300 hover:bg-gray-50 hover:text-gray-900 dark:border-gray-700 dark:bg-[#161616] dark:text-gray-200 dark:hover:bg-gray-800 dark:hover:text-white"
    >
      <span className="max-w-[160px] truncate">{selectedPrompt?.name || '默认提示词'}</span>
      <ChevronDown
        size={14}
        className={cn('shrink-0 text-gray-400 transition-transform', showDropdown && 'rotate-180')}
      />
    </button>
    {showDropdown && (
      <div className="absolute right-0 z-30 mt-2 max-h-72 w-60 overflow-y-auto rounded-card border border-gray-200 bg-white p-1.5 shadow-popover dark:border-gray-800 dark:bg-[#161616]">
        {prompts.length === 0 ? (
          <div className="px-3 py-4 text-center text-xs text-gray-400">暂无自定义提示词</div>
        ) : (
          prompts.map((prompt) => (
            <button
              key={prompt.id}
              type="button"
              onClick={() => onSelect(prompt)}
              className={cn(
                'flex w-full items-center justify-between gap-2 rounded-xl px-3 py-2 text-left text-sm font-semibold transition-colors',
                selectedPrompt?.id === prompt.id
                  ? 'bg-gray-100 text-gray-900 dark:bg-gray-800 dark:text-gray-100'
                  : 'text-gray-600 hover:bg-gray-50 dark:text-gray-300 dark:hover:bg-gray-800/60',
              )}
            >
              <span className="truncate">{prompt.name}</span>
              {prompt.isDefault && (
                <span className="shrink-0 text-xs font-normal text-gray-400">(默认)</span>
              )}
            </button>
          ))
        )}
      </div>
    )}
  </div>
);

export default PromptSelector;
