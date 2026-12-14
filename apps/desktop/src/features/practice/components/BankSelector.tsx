import type { MouseEvent } from 'react';
import {
  AlertCircle,
  BrainCircuit,
  ClipboardCheck,
  Code2,
  FileQuestion,
  Image,
  SlidersHorizontal,
} from 'lucide-react';
import { motion } from 'framer-motion';
import { useNavigate } from '@tanstack/react-router';
import { cn } from '../../../lib/utils';
import {
  ActionButton,
  EmptyState,
  PageHeader,
  PracticeCard,
  SelectInput,
  SurfaceCard,
  ToolbarCard,
} from '../../../components/ui';
import type { QuestionBank, QuestionType } from '../../../api';
import type { PracticeLimitOption } from '../hooks/usePractice';

const bankIcons = [Image, Code2, FileQuestion, BrainCircuit];

const LIMIT_OPTIONS: Array<{ value: PracticeLimitOption; label: string }> = [
  { value: 10, label: '10 题（快速）' },
  { value: 20, label: '20 题（推荐）' },
  { value: 50, label: '50 题（强化）' },
  { value: 1000, label: '全部题目' },
];

type BankSelectorProps = {
  banks: QuestionBank[];
  selectedBankId: number | null;
  practiceLimit: PracticeLimitOption;
  setPracticeLimit: (limit: PracticeLimitOption) => void;
  practiceType: QuestionType | 'all';
  setPracticeType: (type: QuestionType | 'all') => void;
  hasApiKey: boolean;
  aiGradingEnabled: boolean;
  setAiGradingEnabled: (enabled: boolean) => void;
  loading: boolean;
  onSelect: (bankId: number) => void;
  onStart: (bankId: number) => void;
};

const BankSelector = ({
  banks,
  selectedBankId,
  practiceLimit,
  setPracticeLimit,
  practiceType,
  setPracticeType,
  hasApiKey,
  aiGradingEnabled,
  setAiGradingEnabled,
  loading,
  onSelect,
  onStart,
}: BankSelectorProps) => {
  const navigate = useNavigate();
  const isAiSwitchOn = hasApiKey && aiGradingEnabled;

  return (
    <div className="space-y-6">
      <PageHeader title="随机练题" subtitle="配置抽题数量与题型，选择题库开始随机练习" />

      {banks.length > 0 && (
        <ToolbarCard>
          <div className="flex flex-wrap items-center gap-4">
            <div className="flex items-center gap-2 text-sm font-semibold text-gray-600 dark:text-gray-300">
              <SlidersHorizontal
                size={15}
                strokeWidth={1.7}
                className="text-gray-600 dark:text-gray-300"
              />
              <span>练习配置</span>
            </div>
            <div className="flex flex-wrap items-center gap-3">
              <SelectInput
                value={practiceLimit}
                onChange={(e) => setPracticeLimit(Number(e.target.value) as PracticeLimitOption)}
                className="h-10 min-h-10 w-40"
                aria-label="每次练习题数"
              >
                {LIMIT_OPTIONS.map((opt) => (
                  <option key={opt.value} value={opt.value}>
                    {opt.label}
                  </option>
                ))}
              </SelectInput>
              <SelectInput
                value={practiceType}
                onChange={(e) => setPracticeType(e.target.value as QuestionType | 'all')}
                className="h-10 min-h-10 w-36"
                aria-label="选择题型筛选"
              >
                <option value="all">全部题型</option>
                <option value="single">仅单选题</option>
                <option value="multiple">仅多选题</option>
                <option value="boolean">仅判断题</option>
                <option value="fill">仅填空题</option>
                <option value="short">仅简答题</option>
              </SelectInput>
              <span
                aria-hidden="true"
                className="hidden h-5 w-px bg-gray-200/80 sm:inline-block dark:bg-[#2c2c2c]"
              />
              <div
                className="inline-flex h-10 items-center gap-2.5 rounded-control border border-gray-200/80 bg-white px-3 dark:border-[#2c2c2c] dark:bg-[#161616]"
                title={
                  hasApiKey
                    ? '开启后，填空题与简答题提交时自动由 AI 语义判卷'
                    : '请先在系统设置中配置 AI API Key 后启用填空/简答题自动判卷'
                }
              >
                <ClipboardCheck
                  size={14}
                  strokeWidth={1.7}
                  className={cn(
                    isAiSwitchOn
                      ? 'text-gray-900 dark:text-gray-100'
                      : 'text-gray-400 dark:text-gray-500',
                  )}
                />
                <span className="text-xs font-medium text-gray-700 dark:text-gray-200">
                  AI 判卷
                </span>
                {!hasApiKey && (
                  <span className="text-[11px] text-gray-400 dark:text-gray-500">未配置 API</span>
                )}
                <button
                  type="button"
                  role="switch"
                  data-testid="ai-grading-toggle"
                  aria-checked={isAiSwitchOn}
                  aria-label="AI 判卷"
                  disabled={!hasApiKey}
                  onClick={() => setAiGradingEnabled(!aiGradingEnabled)}
                  className={cn(
                    'relative inline-flex h-6 w-11 shrink-0 items-center rounded-full border transition-colors',
                    hasApiKey ? 'cursor-pointer' : 'cursor-not-allowed opacity-50',
                    isAiSwitchOn
                      ? 'border-gray-900 bg-gray-900 dark:border-gray-100 dark:bg-gray-100'
                      : 'border-gray-300 bg-gray-200 dark:border-[#3d3d3d] dark:bg-[#262626]',
                  )}
                >
                  <span
                    className={cn(
                      'inline-block size-4 rounded-full transition-transform',
                      isAiSwitchOn
                        ? 'translate-x-5 bg-white dark:bg-gray-900'
                        : 'translate-x-1 bg-white dark:bg-gray-300',
                    )}
                  />
                </button>
              </div>
            </div>
          </div>
        </ToolbarCard>
      )}

      {banks.length === 0 ? (
        <SurfaceCard padding="p-8">
          <EmptyState
            icon={AlertCircle}
            title="暂无题库"
            description="请先创建题库并添加题目，然后回来开始随机练习。"
            action={
              <ActionButton onClick={() => void navigate({ to: '/question-preview' })}>
                前往题库管理
              </ActionButton>
            }
          />
        </SurfaceCard>
      ) : (
        <div className="grid grid-cols-1 gap-6 md:grid-cols-2 lg:grid-cols-3">
          {banks.map((bank, index) => (
            <motion.div
              key={bank.id}
              initial={{ opacity: 0, y: 18 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ delay: index * 0.04 }}
              className="h-full"
            >
              <PracticeCard
                bank={bank}
                icon={bankIcons[index % bankIcons.length]}
                index={index}
                selected={selectedBankId === bank.id}
                onSelect={() => onSelect(bank.id)}
                onStart={(e: MouseEvent<HTMLButtonElement>) => {
                  e.stopPropagation();
                  if (!loading) onStart(bank.id);
                }}
              />
            </motion.div>
          ))}
        </div>
      )}
    </div>
  );
};

export default BankSelector;
