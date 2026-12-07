import { CheckCircle2, Circle } from 'lucide-react';
import type { QuestionType } from '../../../api';
import type { QuestionTypeTab } from '../hooks/useManualEntryForm';

type CheckSidebarProps = {
  selectedBankName: string | undefined;
  currentQuestionType: QuestionTypeTab | undefined;
  activeTab: QuestionType;
  hasContent: boolean;
  hasValidOptions: boolean;
  hasAnswer: boolean;
  optionCount: number;
  blankCount: number;
};

const CheckRow = ({ done, label, detail }: { done: boolean; label: string; detail: string }) => (
  <div className="flex items-center justify-between gap-2 rounded-xl border border-gray-200/70 bg-surface px-3.5 py-2.5 dark:border-[#27272d] dark:bg-[#1a1a1f]">
    <span className="flex items-center gap-2 text-gray-600 dark:text-gray-300">
      {done ? (
        <CheckCircle2 size={15} className="shrink-0 text-success" />
      ) : (
        <Circle size={15} className="shrink-0 text-gray-300 dark:text-gray-600" />
      )}
      {label}
    </span>
    <span className="max-w-[120px] truncate text-xs font-semibold text-gray-800 dark:text-gray-100">
      {detail}
    </span>
  </div>
);

const CheckSidebar = ({
  selectedBankName,
  currentQuestionType,
  activeTab,
  hasContent,
  hasValidOptions,
  hasAnswer,
  optionCount,
  blankCount,
}: CheckSidebarProps) => (
  <aside className="space-y-4 rounded-card border border-gray-200/90 bg-white p-5 dark:border-[#27272d] dark:bg-[#141417]">
    <div>
      <h3 className="text-sm font-semibold text-gray-900 dark:text-gray-100">录入检查清单</h3>
      <p className="mt-1 text-xs leading-5 text-gray-500 dark:text-gray-400">
        当前题型：{currentQuestionType?.label}（支持 Ctrl + Enter 快捷提交）
      </p>
    </div>
    <div className="space-y-2.5 text-sm">
      <CheckRow
        done={Boolean(selectedBankName)}
        label="目标题库"
        detail={selectedBankName || '未选择'}
      />
      <CheckRow done={hasContent} label="题干内容" detail={hasContent ? '已填写' : '待填写'} />
      {(activeTab === 'single' || activeTab === 'multiple') && (
        <CheckRow
          done={hasValidOptions}
          label="有效选项"
          detail={hasValidOptions ? `共 ${optionCount} 项` : '至少 2 项'}
        />
      )}
      {activeTab === 'fill' && (
        <CheckRow done={blankCount > 0} label="空栏标记" detail={`${blankCount} 个`} />
      )}
      <CheckRow
        done={hasAnswer}
        label={activeTab === 'short' ? '参考答案' : '正确答案'}
        detail={activeTab === 'short' ? '可选' : hasAnswer ? '已设置' : '待设置'}
      />
    </div>
  </aside>
);

export default CheckSidebar;
