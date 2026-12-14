import { useRef, type FormEvent, type KeyboardEvent } from 'react';
import { ArrowLeft, Plus, Save, Send, Trash2 } from 'lucide-react';
import { motion } from 'framer-motion';
import { useNavigate } from '@tanstack/react-router';
import { cn } from '../lib/utils';
import ConfirmDialog from '../components/ConfirmDialog';
import {
  QuestionMediaInsertButton,
  QuestionMediaStrip,
  handleTextareaImagePaste,
} from '../components/QuestionMediaStrip';
import {
  ActionButton,
  AlertBanner,
  Field,
  PageHeader,
  SegmentedTabs,
  SelectInput,
  SurfaceCard,
  TextareaInput,
  ToolbarCard,
} from '../components/ui';
import CheckSidebar from '../features/questions/components/CheckSidebar';
import FillBlankAnswers from '../features/questions/components/FillBlankAnswers';
import OptionList from '../features/questions/components/OptionList';
import { questionTypes, useManualEntryForm } from '../features/questions/hooks/useManualEntryForm';

const ManualEntry = () => {
  const navigate = useNavigate();
  const contentInputRef = useRef<HTMLTextAreaElement>(null);
  const analysisInputRef = useRef<HTMLTextAreaElement>(null);

  const {
    banks,
    selectedBankId,
    setSelectedBankId,
    activeTab,
    formData,
    setFormData,
    errors,
    submitting,
    savingDraft,
    draftLoaded,
    blankCount,
    selectedBank,
    currentQuestionType,
    hasValidOptions,
    hasAnswer,
    leaveConfirmOpen,
    setLeaveConfirmOpen,
    handleTabChange,
    addOption,
    removeOption,
    updateOption,
    toggleMultipleAnswer,
    insertBlank,
    updateFillAnswer,
    handleSubmit,
    handleSaveDraft,
    handleDiscardDraft,
    handleBack,
    navigateBack,
  } = useManualEntryForm();

  const handleInsertBlankAtCursor = () => {
    const el = contentInputRef.current;
    insertBlank(el?.selectionStart, el?.selectionEnd);
    requestAnimationFrame(() => el?.focus());
  };

  const handleFormSubmit = (e: FormEvent) => {
    e.preventDefault();
    void handleSubmit();
  };

  const handleFormKeyDown = (e: KeyboardEvent<HTMLFormElement>) => {
    if ((e.ctrlKey || e.metaKey) && e.key === 'Enter' && !submitting) {
      e.preventDefault();
      void handleSubmit();
    }
  };

  return (
    <form
      onSubmit={handleFormSubmit}
      onKeyDown={handleFormKeyDown}
      className="mx-auto max-w-5xl space-y-6"
    >
      <PageHeader
        title="手动录入"
        subtitle="创建新题目到题库中"
        actions={
          <ActionButton variant="secondary" icon={ArrowLeft} onClick={handleBack}>
            返回题库
          </ActionButton>
        }
      />

      {draftLoaded && (
        <motion.div initial={{ opacity: 0, y: -10 }} animate={{ opacity: 1, y: 0 }}>
          <AlertBanner type="info">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <span>已恢复上次保存的草稿内容</span>
              <button
                type="button"
                onClick={() => void handleDiscardDraft()}
                className="inline-flex items-center gap-1 font-semibold text-gray-900 underline underline-offset-2 hover:opacity-80 dark:text-gray-100"
              >
                <Trash2 size={13} />
                清空草稿
              </button>
            </div>
          </AlertBanner>
        </motion.div>
      )}

      {errors.length > 0 && (
        <motion.div initial={{ opacity: 0, y: -10 }} animate={{ opacity: 1, y: 0 }}>
          <AlertBanner type="danger" title="请检查以下内容">
            <div className="space-y-1">
              {errors.map((error, index) => (
                <p key={index}>{error}</p>
              ))}
            </div>
          </AlertBanner>
        </motion.div>
      )}

      <ToolbarCard>
        <div className="flex flex-col gap-3 sm:flex-row sm:items-end">
          <Field label="目标题库" required className="flex-1">
            <SelectInput
              value={selectedBankId || ''}
              onChange={(e) =>
                setSelectedBankId(e.target.value ? parseInt(e.target.value, 10) : null)
              }
            >
              <option value="">请选择题库</option>
              {banks.map((bank) => (
                <option key={bank.id} value={bank.id}>
                  {bank.name}
                </option>
              ))}
            </SelectInput>
          </Field>
          {banks.length === 0 && (
            <ActionButton
              variant="secondary"
              icon={Plus}
              onClick={() => void navigate({ to: '/question-preview' })}
            >
              前往创建题库
            </ActionButton>
          )}
        </div>
      </ToolbarCard>

      <SurfaceCard className="overflow-hidden" padding="p-0">
        <div className="flex flex-wrap items-center justify-between gap-4 border-b border-gray-100 p-5 dark:border-gray-700">
          <SegmentedTabs
            tabs={questionTypes}
            value={activeTab}
            onChange={handleTabChange}
            className="max-w-full overflow-x-auto"
          />
          {activeTab === 'fill' && (
            <ActionButton size="sm" variant="secondary" onClick={handleInsertBlankAtCursor}>
              + 光标处插入空栏
            </ActionButton>
          )}
        </div>

        <div className="grid gap-6 p-6 xl:grid-cols-[minmax(0,1fr)_272px]">
          <div className="space-y-6">
            <Field
              label="题目内容"
              required
              hint={
                activeTab === 'fill'
                  ? blankCount > 0
                    ? `已识别 ${blankCount} 个空栏（支持 Ctrl+V 粘贴截图）`
                    : '可使用 ___、＿＿、（ ）或点击上方「光标处插入空栏」标记空位，支持 Ctrl+V 粘贴截图'
                  : '支持直接 Ctrl+V 粘贴截图或点击右侧「插入图片」'
              }
            >
              <div className="mb-1.5 flex justify-end">
                <QuestionMediaInsertButton
                  value={formData.content}
                  onChange={(next) => setFormData((prev) => ({ ...prev, content: next }))}
                  textareaRef={contentInputRef}
                  disabled={submitting}
                />
              </div>
              <textarea
                ref={contentInputRef}
                rows={5}
                value={formData.content}
                onChange={(e) => setFormData((prev) => ({ ...prev, content: e.target.value }))}
                onPaste={(e) =>
                  void handleTextareaImagePaste(
                    e,
                    formData.content,
                    (next) => setFormData((prev) => ({ ...prev, content: next })),
                    contentInputRef,
                  )
                }
                className="ui-control min-h-[140px] w-full resize-y px-4 py-3 text-sm leading-6 placeholder:text-gray-400"
                placeholder="在此输入题干内容（支持 Ctrl+V 粘贴截图）..."
              />
              <QuestionMediaStrip
                value={formData.content}
                onChange={(next) => setFormData((prev) => ({ ...prev, content: next }))}
              />
            </Field>

            {(activeTab === 'single' || activeTab === 'multiple') && (
              <OptionList
                options={formData.options}
                activeTab={activeTab}
                answer={formData.answer}
                answers={formData.answers}
                onUpdateOption={updateOption}
                onRemoveOption={removeOption}
                onSelectAnswer={(id) => setFormData((prev) => ({ ...prev, answer: id }))}
                onToggleMultiple={toggleMultipleAnswer}
                onAddOption={addOption}
              />
            )}

            {activeTab === 'boolean' && (
              <Field label="正确答案" required>
                <div className="grid gap-3 sm:grid-cols-2">
                  {['正确', '错误'].map((val) => (
                    <label
                      key={val}
                      className={cn(
                        'flex cursor-pointer items-center gap-3 rounded-control border p-3.5 text-sm font-medium transition-colors focus-within:ring-2 focus-within:ring-gray-400/40',
                        formData.answer === val
                          ? 'border-gray-900 bg-gray-100 text-gray-900 dark:border-gray-200 dark:bg-gray-800 dark:text-gray-100'
                          : 'border-gray-200 bg-white text-gray-600 hover:border-gray-400 hover:bg-gray-50 dark:border-gray-800 dark:bg-[#161616] dark:text-gray-300 dark:hover:bg-gray-800/60',
                      )}
                    >
                      <span
                        className={cn(
                          'flex size-4 items-center justify-center rounded-full border-2 transition-colors',
                          formData.answer === val
                            ? 'border-primary bg-primary'
                            : 'border-gray-300 dark:border-gray-600',
                        )}
                      >
                        {formData.answer === val && (
                          <span className="size-1.5 rounded-full bg-primary-foreground" />
                        )}
                      </span>
                      <input
                        type="radio"
                        name="manualBooleanAnswer"
                        className="sr-only"
                        checked={formData.answer === val}
                        onChange={() => setFormData((prev) => ({ ...prev, answer: val }))}
                      />
                      {val}
                    </label>
                  ))}
                </div>
              </Field>
            )}

            {activeTab === 'fill' && (
              <FillBlankAnswers
                blankCount={blankCount}
                fillAnswers={formData.fillAnswers}
                onUpdateFillAnswer={updateFillAnswer}
              />
            )}

            {activeTab === 'short' && (
              <Field label="参考答案" hint="简答题答案可选，可在这里写入参考要点">
                <TextareaInput
                  rows={4}
                  value={formData.answer}
                  onChange={(e) => setFormData((prev) => ({ ...prev, answer: e.target.value }))}
                  className="min-h-[120px]"
                  placeholder="输入参考答案（可选）..."
                />
              </Field>
            )}

            <Field label="解析说明" hint="可补充解题思路、易错点或知识点说明，支持插入图片">
              <div className="mb-1.5 flex justify-end">
                <QuestionMediaInsertButton
                  value={formData.analysis}
                  onChange={(next) => setFormData((prev) => ({ ...prev, analysis: next }))}
                  textareaRef={analysisInputRef}
                  disabled={submitting}
                />
              </div>
              <textarea
                ref={analysisInputRef}
                rows={4}
                value={formData.analysis}
                onChange={(e) => setFormData((prev) => ({ ...prev, analysis: e.target.value }))}
                onPaste={(e) =>
                  void handleTextareaImagePaste(
                    e,
                    formData.analysis,
                    (next) => setFormData((prev) => ({ ...prev, analysis: next })),
                    analysisInputRef,
                  )
                }
                className="ui-control min-h-[110px] w-full resize-y px-4 py-3 text-sm leading-6"
                placeholder="输入答案解析（支持 Ctrl+V 粘贴截图）..."
              />
              <QuestionMediaStrip
                value={formData.analysis}
                onChange={(next) => setFormData((prev) => ({ ...prev, analysis: next }))}
              />
            </Field>
          </div>

          <CheckSidebar
            selectedBankName={selectedBank?.name}
            currentQuestionType={currentQuestionType}
            activeTab={activeTab}
            hasContent={formData.content.trim().length > 0}
            hasValidOptions={hasValidOptions}
            hasAnswer={hasAnswer}
            optionCount={formData.options.filter((o) => o.text.trim() !== '').length}
            blankCount={blankCount}
          />
        </div>

        <div className="flex flex-col gap-3 border-t border-gray-100 px-6 py-5 dark:border-gray-700 sm:flex-row sm:items-center sm:justify-end">
          <ActionButton
            variant="secondary"
            icon={Save}
            onClick={() => void handleSaveDraft()}
            disabled={savingDraft}
            loading={savingDraft}
          >
            {savingDraft ? '保存中...' : '保存草稿'}
          </ActionButton>
          <ActionButton type="submit" icon={Send} disabled={submitting} loading={submitting}>
            {submitting ? '提交中...' : '立即提交'}
          </ActionButton>
        </div>
      </SurfaceCard>

      <ConfirmDialog
        open={leaveConfirmOpen}
        onClose={() => setLeaveConfirmOpen(false)}
        onConfirm={navigateBack}
        title="离开手动录入"
        message="当前表单有未提交的内容，直接返回将丢失本次编辑（可先点击「保存草稿」）。确定离开吗？"
        confirmText="确认离开"
        type="warning"
      />
    </form>
  );
};

export default ManualEntry;
