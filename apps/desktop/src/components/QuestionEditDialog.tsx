import { useState, useMemo, useRef, type FormEvent } from 'react';
import { Plus, Trash2 } from 'lucide-react';
import { cn } from '../lib/utils';
import Dialog from './Dialog';
import {
  QuestionMediaInsertButton,
  QuestionMediaStrip,
  handleTextareaImagePaste,
} from './QuestionMediaStrip';
import { ActionButton, AlertBanner, SelectInput, TextareaInput, TextInput } from './ui';
import { countFillBlanks } from '../lib/fillBlank';
import type {
  CreateQuestionInput,
  KnowledgePoint,
  Question,
  QuestionOption,
  QuestionType,
} from '../api';

const typeOptions = [
  { value: 'single', label: '单选题' },
  { value: 'multiple', label: '多选题' },
  { value: 'boolean', label: '判断题' },
  { value: 'fill', label: '填空题' },
  { value: 'short', label: '简答题' },
];

type QuestionEditDialogErrors = {
  content?: string;
  options?: string;
  answer?: string;
  submit?: string;
};

type EditableQuestion = Pick<Question, 'type' | 'content' | 'options' | 'answer' | 'analysis'>;

type QuestionEditDialogProps = {
  open: boolean;
  onClose: () => void;
  question: EditableQuestion | null;
  onSave: (data: CreateQuestionInput) => Promise<void>;
  loading?: boolean;
  knowledgePoints?: KnowledgePoint[];
  initialKnowledgePointIds?: number[];
  onSaveKnowledgePoints?: (kpIds: number[]) => Promise<void>;
};

const buildInitialFillAnswers = (question: EditableQuestion | null): string[] => {
  if (!question || question.type !== 'fill') return [];
  const bc = countFillBlanks(question.content);
  const parsed = String(question.answer || '').split('|');
  const next = parsed.map((v) => String(v ?? ''));
  while (next.length < bc) next.push('');
  if (next.length > bc) next.length = bc;
  return next;
};

const QuestionEditForm = ({
  onClose,
  question,
  onSave,
  loading = false,
  onSubmittingChange,
  knowledgePoints,
  initialKnowledgePointIds,
  onSaveKnowledgePoints,
}: {
  onClose: () => void;
  question: EditableQuestion;
  onSave: (data: CreateQuestionInput) => Promise<void>;
  loading: boolean;
  onSubmittingChange: (value: boolean) => void;
  knowledgePoints?: KnowledgePoint[];
  initialKnowledgePointIds?: number[];
  onSaveKnowledgePoints?: (kpIds: number[]) => Promise<void>;
}) => {
  const [type, setType] = useState<QuestionType>(question.type || 'single');
  const [content, setContent] = useState(question.content || '');
  const [options, setOptions] = useState<QuestionOption[]>(
    question.options ? question.options.map((o) => ({ ...o })) : [],
  );
  const [answer, setAnswer] = useState(question.answer || '');
  const [fillAnswers, setFillAnswers] = useState<string[]>(() => buildInitialFillAnswers(question));
  const [analysis, setAnalysis] = useState(question.analysis || '');
  const [selectedKpIds, setSelectedKpIds] = useState<number[]>(() =>
    initialKnowledgePointIds ? [...initialKnowledgePointIds] : [],
  );
  const [errors, setErrors] = useState<QuestionEditDialogErrors>({});
  const [submitting, setSubmitting] = useState(false);
  const contentRef = useRef<HTMLTextAreaElement>(null);
  const analysisRef = useRef<HTMLTextAreaElement>(null);

  const blankCount = useMemo(() => {
    if (type !== 'fill') return 0;
    return countFillBlanks(content);
  }, [type, content]);

  const normalizedFillAnswers = useMemo(() => {
    if (type !== 'fill') return [];
    const next = [...fillAnswers];
    while (next.length < blankCount) next.push('');
    return next.slice(0, blankCount);
  }, [type, fillAnswers, blankCount]);

  const effectiveAnswer = type === 'fill' ? normalizedFillAnswers.join('|') : answer;

  const validate = () => {
    const newErrors: QuestionEditDialogErrors = {};

    if (!content.trim()) {
      newErrors.content = '题干内容不能为空';
    }

    if (type === 'single' || type === 'multiple') {
      const validOpts = options.filter((o) => o.text.trim() !== '');
      if (validOpts.length < 2) {
        newErrors.options = '至少需要 2 个非空选项';
      }
      if (!answer) {
        newErrors.answer = '请选择正确答案';
      } else if (type === 'single') {
        const chosen = options.find((o) => o.id === answer);
        if (!chosen || chosen.text.trim() === '') {
          newErrors.answer = '所选正确答案对应的选项内容不能为空';
        }
      } else {
        const selectedIds = answer.split('|').filter(Boolean);
        if (selectedIds.length === 0) {
          newErrors.answer = '请选择正确答案';
        } else if (
          selectedIds.some((id) => {
            const chosen = options.find((o) => o.id === id);
            return !chosen || chosen.text.trim() === '';
          })
        ) {
          newErrors.answer = '所选正确答案包含空白选项';
        }
      }
    }

    if (type === 'boolean' && !answer) {
      newErrors.answer = '请选择正确答案';
    }

    if (type === 'fill') {
      const bc = countFillBlanks(content);
      const answerCount = effectiveAnswer.split('|').filter((a) => a.trim()).length;
      if (bc === 0) {
        newErrors.content = '填空题题干中需要包含空栏标记（___、＿＿、（ ）或 ( )）';
      } else if (bc !== answerCount) {
        newErrors.answer = `答案数量(${answerCount})与空栏数量(${bc})不匹配`;
      }
    }

    setErrors(newErrors);
    return Object.keys(newErrors).length === 0;
  };

  const handleSubmit = async (e: FormEvent<HTMLFormElement>) => {
    e.preventDefault();

    if (!validate()) return;

    setSubmitting(true);
    onSubmittingChange(true);
    setErrors({});
    try {
      let finalOptions: QuestionOption[] | null = null;
      let finalAnswer = effectiveAnswer.trim();

      if (type === 'single' || type === 'multiple') {
        const nonEmpty = options.filter((o) => o.text.trim() !== '');
        const idMap = new Map<string, string>();
        finalOptions = nonEmpty.map((o, i) => {
          const newId = String.fromCharCode(65 + i);
          idMap.set(o.id, newId);
          return { id: newId, text: o.text.trim() };
        });
        if (type === 'single') {
          finalAnswer = idMap.get(answer) || answer;
        } else {
          finalAnswer = answer
            .split('|')
            .map((id) => idMap.get(id))
            .filter((id): id is string => Boolean(id))
            .sort()
            .join('|');
        }
      }

      if (onSaveKnowledgePoints) {
        const prevSorted = [...(initialKnowledgePointIds ?? [])].sort((a, b) => a - b);
        const nextSorted = [...selectedKpIds].sort((a, b) => a - b);
        const kpChanged =
          prevSorted.length !== nextSorted.length ||
          prevSorted.some((id, idx) => id !== nextSorted[idx]);
        if (kpChanged) {
          await onSaveKnowledgePoints(nextSorted);
        }
      }

      await onSave({
        type,
        content: content.trim(),
        options: finalOptions,
        answer: finalAnswer,
        analysis: analysis.trim() || null,
      });
    } catch (err) {
      setErrors({ submit: err instanceof Error ? err.message : '保存题目失败，请重试' });
    } finally {
      setSubmitting(false);
      onSubmittingChange(false);
    }
  };

  const addOption = () => {
    const nextId = String.fromCharCode(65 + options.length);
    setOptions([...options, { id: nextId, text: '' }]);
  };

  const removeOption = (index: number) => {
    const newOptions = options.filter((_, i) => i !== index);
    const reindexed = newOptions.map((opt, i) => ({
      ...opt,
      id: String.fromCharCode(65 + i),
    }));
    setOptions(reindexed);
    if (type === 'single') {
      const removedId = options[index].id;
      if (answer === removedId) {
        setAnswer('');
      } else {
        const answerIndex = options.findIndex((o) => o.id === answer);
        if (answerIndex > index) {
          setAnswer(String.fromCharCode(65 + answerIndex - 1));
        }
      }
    } else if (type === 'multiple') {
      const removedId = options[index].id;
      const answerIds = answer.split('|').filter((id) => id !== removedId);
      const newAnswerIds = answerIds.map((id) => {
        const oldIndex = options.findIndex((o) => o.id === id);
        if (oldIndex > index) {
          return String.fromCharCode(65 + oldIndex - 1);
        }
        return id;
      });
      setAnswer(newAnswerIds.join('|'));
    }
  };

  const updateOptionText = (index: number, text: string) => {
    const newOptions = [...options];
    newOptions[index] = { ...newOptions[index], text };
    setOptions(newOptions);
  };

  const handleSingleAnswer = (optionId: string) => setAnswer(optionId);

  const handleMultipleAnswer = (optionId: string) => {
    const currentAnswers = answer ? answer.split('|').filter(Boolean) : [];
    if (currentAnswers.includes(optionId)) {
      setAnswer(currentAnswers.filter((id) => id !== optionId).join('|'));
    } else {
      setAnswer([...currentAnswers, optionId].sort().join('|'));
    }
  };

  const insertBlank = () => {
    const el = contentRef.current;
    const start = el?.selectionStart ?? content.length;
    const end = el?.selectionEnd ?? start;
    setContent(`${content.slice(0, start)} ___ ${content.slice(end)}`);
    requestAnimationFrame(() => el?.focus());
  };

  const updateFillAnswer = (index: number, value: string) => {
    setFillAnswers((prev) => {
      const next = [...prev];
      while (next.length < blankCount) next.push('');
      next[index] = value;
      return next;
    });
  };

  return (
    <form onSubmit={handleSubmit} className="space-y-5">
      {errors.submit && <AlertBanner type="danger">{errors.submit}</AlertBanner>}

      <div>
        <label className="mb-2 block text-sm font-semibold text-gray-700 dark:text-gray-200">
          题型
        </label>
        <SelectInput
          value={type}
          onChange={(e) => {
            const nextType = e.target.value as QuestionType;
            const prevType = type;
            setType(nextType);
            if (prevType === 'single' && nextType === 'multiple') {
              setAnswer(answer);
            } else if (prevType === 'multiple' && nextType === 'single') {
              setAnswer(answer.split('|').filter(Boolean)[0] || '');
            } else {
              setAnswer('');
            }
            if ((nextType === 'single' || nextType === 'multiple') && options.length === 0) {
              setOptions([
                { id: 'A', text: '' },
                { id: 'B', text: '' },
                { id: 'C', text: '' },
                { id: 'D', text: '' },
              ]);
            }
          }}
        >
          {typeOptions.map((opt) => (
            <option key={opt.value} value={opt.value}>
              {opt.label}
            </option>
          ))}
        </SelectInput>
      </div>

      <div>
        <div className="mb-2 flex items-center justify-between gap-3">
          <label className="block text-sm font-semibold text-gray-700 dark:text-gray-200">
            题干 <span className="text-danger">*</span>
          </label>
          <div className="flex items-center gap-3">
            <QuestionMediaInsertButton
              value={content}
              onChange={setContent}
              textareaRef={contentRef}
              disabled={submitting || loading}
            />
            {type === 'fill' && (
              <button
                type="button"
                onClick={insertBlank}
                className="text-xs font-medium text-gray-700 hover:text-gray-900 hover:underline dark:text-gray-300 dark:hover:text-white"
              >
                + 光标处插入空栏
              </button>
            )}
          </div>
        </div>
        <textarea
          ref={contentRef}
          value={content}
          onChange={(e) => setContent(e.target.value)}
          onPaste={(e) => void handleTextareaImagePaste(e, content, setContent, contentRef)}
          rows={4}
          placeholder={
            type === 'fill'
              ? '请输入题干，使用 ___、＿＿、（ ）或 ( ) 表示空栏，支持 Ctrl+V 粘贴截图'
              : '请输入题干内容，支持 Ctrl+V 粘贴截图'
          }
          className={cn(
            'ui-control w-full resize-y px-4 py-3 text-sm leading-6',
            errors.content && 'border-danger',
          )}
        />
        <QuestionMediaStrip value={content} onChange={setContent} />
        {errors.content && <p className="mt-1 text-xs text-danger">{errors.content}</p>}
      </div>

      {(type === 'single' || type === 'multiple') && (
        <div>
          <label className="mb-2 block text-sm font-semibold text-gray-700 dark:text-gray-200">
            选项 <span className="text-danger">*</span>
          </label>
          <div className="space-y-2.5">
            {options.map((opt, index) => (
              <div key={opt.id} className="flex items-center gap-3">
                {type === 'single' ? (
                  <input
                    type="radio"
                    name="editSingleAnswer"
                    checked={answer === opt.id}
                    onChange={() => handleSingleAnswer(opt.id)}
                    className="size-4 accent-gray-900 dark:accent-gray-100"
                    aria-label={`设 ${opt.id} 为正确答案`}
                  />
                ) : (
                  <input
                    type="checkbox"
                    checked={answer.split('|').includes(opt.id)}
                    onChange={() => handleMultipleAnswer(opt.id)}
                    className="size-4 rounded accent-gray-900 dark:accent-gray-100"
                    aria-label={`勾选 ${opt.id} 为正确答案`}
                  />
                )}
                <span className="w-6 text-sm font-semibold text-gray-500 dark:text-gray-400">
                  {opt.id}.
                </span>
                <TextInput
                  value={opt.text}
                  onChange={(e) => updateOptionText(index, e.target.value)}
                  placeholder={`选项 ${opt.id}`}
                  className="flex-1"
                />
                {options.length > 2 && (
                  <button
                    type="button"
                    onClick={() => removeOption(index)}
                    aria-label={`删除选项 ${opt.id}`}
                    title={`删除选项 ${opt.id}`}
                    className="rounded-lg p-2 text-gray-400 transition-colors hover:bg-red-50 hover:text-danger dark:hover:bg-red-900/20"
                  >
                    <Trash2 size={16} />
                  </button>
                )}
              </div>
            ))}
            {options.length < 8 && (
              <button
                type="button"
                onClick={addOption}
                className="flex items-center gap-1.5 text-sm font-medium text-gray-700 hover:text-gray-900 hover:underline dark:text-gray-300 dark:hover:text-white"
              >
                <Plus size={16} />
                添加选项
              </button>
            )}
          </div>
          {errors.options && <p className="mt-1 text-xs text-danger">{errors.options}</p>}
          {errors.answer && <p className="mt-1 text-xs text-danger">{errors.answer}</p>}
        </div>
      )}

      {type === 'boolean' && (
        <div>
          <label className="mb-2 block text-sm font-semibold text-gray-700 dark:text-gray-200">
            答案 <span className="text-danger">*</span>
          </label>
          <div className="flex gap-4">
            {['正确', '错误'].map((val) => (
              <label key={val} className="flex cursor-pointer items-center gap-2">
                <input
                  type="radio"
                  name="booleanAnswer"
                  checked={answer === val}
                  onChange={() => setAnswer(val)}
                  className="size-4 text-primary"
                />
                <span className="text-sm text-gray-700 dark:text-gray-200">{val}</span>
              </label>
            ))}
          </div>
          {errors.answer && <p className="mt-1 text-xs text-danger">{errors.answer}</p>}
        </div>
      )}

      {type === 'fill' && (
        <div>
          <label className="mb-2 block text-sm font-semibold text-gray-700 dark:text-gray-200">
            答案 <span className="text-danger">*</span>
          </label>
          {blankCount === 0 ? (
            <p className="text-sm text-gray-500 dark:text-gray-400">
              请先在题干中插入空栏标记（___、＿＿、（ ）或 ( )）
            </p>
          ) : (
            <div className="space-y-2.5">
              {Array.from({ length: blankCount }).map((_, index) => (
                <div key={index} className="flex items-center gap-3">
                  <span className="w-16 text-sm text-gray-500 dark:text-gray-400">
                    第 {index + 1} 空
                  </span>
                  <TextInput
                    value={normalizedFillAnswers[index] || ''}
                    onChange={(e) => updateFillAnswer(index, e.target.value)}
                    placeholder={`请输入第 ${index + 1} 空的答案`}
                    error={Boolean(errors.answer)}
                  />
                </div>
              ))}
            </div>
          )}
          {errors.answer && <p className="mt-1 text-xs text-danger">{errors.answer}</p>}
        </div>
      )}

      {type === 'short' && (
        <div>
          <label className="mb-2 block text-sm font-semibold text-gray-700 dark:text-gray-200">
            参考答案（可选）
          </label>
          <TextareaInput
            value={answer}
            onChange={(e) => setAnswer(e.target.value)}
            rows={3}
            placeholder="请输入参考答案（可选）"
          />
        </div>
      )}

      <div>
        <div className="mb-2 flex items-center justify-between gap-3">
          <label className="block text-sm font-semibold text-gray-700 dark:text-gray-200">
            解析（可选）
          </label>
          <QuestionMediaInsertButton
            value={analysis}
            onChange={setAnalysis}
            textareaRef={analysisRef}
            disabled={submitting || loading}
          />
        </div>
        <textarea
          ref={analysisRef}
          value={analysis}
          onChange={(e) => setAnalysis(e.target.value)}
          onPaste={(e) => void handleTextareaImagePaste(e, analysis, setAnalysis, analysisRef)}
          rows={3}
          placeholder="请输入题目解析（支持 Ctrl+V 粘贴截图）"
          className="ui-control w-full resize-y px-4 py-3 text-sm leading-6"
        />
        <QuestionMediaStrip value={analysis} onChange={setAnalysis} />
      </div>

      {knowledgePoints && knowledgePoints.length > 0 && onSaveKnowledgePoints && (
        <div>
          <div className="mb-2 flex items-center justify-between gap-2">
            <label className="block text-sm font-semibold text-gray-700 dark:text-gray-200">
              所属知识点（可选）
            </label>
            <span className="text-[11px] text-gray-400 dark:text-gray-500">
              手动修改后将优先保留，不会被自动归纳覆盖
            </span>
          </div>
          <div className="flex flex-wrap gap-2">
            {knowledgePoints.map((kp) => {
              const selected = selectedKpIds.includes(kp.id);
              return (
                <button
                  key={kp.id}
                  type="button"
                  disabled={submitting || loading}
                  onClick={() =>
                    setSelectedKpIds((prev) =>
                      prev.includes(kp.id) ? prev.filter((id) => id !== kp.id) : [...prev, kp.id],
                    )
                  }
                  className={cn(
                    'inline-flex items-center rounded-full border px-3 py-1 text-xs font-medium transition-colors',
                    selected
                      ? 'border-blue-500 bg-blue-50 text-blue-700 dark:border-sky-400/70 dark:bg-sky-950/50 dark:text-sky-300'
                      : 'border-gray-200 bg-white text-gray-600 hover:border-gray-300 hover:text-gray-900 dark:border-gray-700 dark:bg-[#1a1a1a] dark:text-gray-300 dark:hover:border-gray-600',
                  )}
                >
                  {kp.name}
                </button>
              );
            })}
          </div>
        </div>
      )}

      <div className="flex justify-end gap-3 border-t border-gray-100 pt-4 dark:border-gray-700">
        <ActionButton
          type="button"
          variant="secondary"
          onClick={onClose}
          disabled={submitting || loading}
        >
          取消
        </ActionButton>
        <ActionButton
          type="submit"
          disabled={submitting || loading}
          loading={submitting || loading}
        >
          保存
        </ActionButton>
      </div>
    </form>
  );
};

const QuestionEditDialog = ({
  open,
  onClose,
  question,
  onSave,
  loading = false,
  knowledgePoints,
  initialKnowledgePointIds,
  onSaveKnowledgePoints,
}: QuestionEditDialogProps) => {
  const [submitting, setSubmitting] = useState(false);
  const kpKey = initialKnowledgePointIds ? initialKnowledgePointIds.join(',') : '';
  const formKey = question
    ? `${question.type}-${question.content}-${question.answer}-${question.analysis ?? ''}-${kpKey}`
    : 'empty';

  return (
    <Dialog
      open={open}
      onClose={submitting || loading ? () => {} : onClose}
      title="编辑题目"
      size="lg"
    >
      {open && question && (
        <QuestionEditForm
          key={formKey}
          onClose={onClose}
          question={question}
          onSave={onSave}
          loading={loading}
          onSubmittingChange={setSubmitting}
          knowledgePoints={knowledgePoints}
          initialKnowledgePointIds={initialKnowledgePointIds}
          onSaveKnowledgePoints={onSaveKnowledgePoints}
        />
      )}
    </Dialog>
  );
};

export default QuestionEditDialog;
