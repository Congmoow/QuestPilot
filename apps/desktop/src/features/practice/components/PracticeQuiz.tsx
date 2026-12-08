import { useEffect, useState } from 'react';
import {
  Check,
  CheckCircle,
  ChevronLeft,
  ChevronRight,
  Flag,
  LogOut,
  ThumbsDown,
  ThumbsUp,
  XCircle,
} from 'lucide-react';
import { AnimatePresence, motion } from 'framer-motion';
import { cn } from '../../../lib/utils';
import { getEffectiveBlankCount } from '../../../lib/fillBlank';
import CodeAwareText from '../../../components/CodeAwareText';
import ConfirmDialog from '../../../components/ConfirmDialog';
import {
  ActionButton,
  AlertBanner,
  AnswerOptionCard,
  QuizShell,
  TextareaInput,
  TextInput,
  TypeBadge,
} from '../../../components/ui';
import type {
  AnswerCardState,
  PracticeAnswerMap,
  PracticeQuestion,
} from '../../../types/viewModels';
import { TYPE_LABELS } from '../../../lib/questionLabels';
import { preloadMathEngine } from '../../../lib/mathGrading';
import { normalizeFillAnswer } from '../../../lib/practiceHelpers';

export type SharedQuizProps = {
  questions: PracticeQuestion[];
  currentIndex: number;
  currentQuestion: PracticeQuestion | null;
  userAnswers: PracticeAnswerMap;
  submitted: boolean;
  showResult: boolean;
  selfEvaluations: Record<number, boolean>;
  needsSelfEval: boolean;
  answeredCount: number;
  canSubmit: boolean;
  finishing?: boolean;
  exitLabel?: string;
  handleAnswer: (questionId: number, answer: string) => void;
  handleFillAnswer: (questionId: number, blankCount: number, index: number, value: string) => void;
  toggleMultipleAnswer: (questionId: number, option: string) => void;
  submitAnswer: () => void;
  evaluateShortAnswer: (questionId: number, ok: boolean) => void;
  prevQuestion: () => void;
  nextQuestion: () => void;
  finishPractice: (onlyAnswered?: boolean) => Promise<void> | void;
  restart: () => void;
  isCorrect: (question: PracticeQuestion) => boolean;
};

const PracticeQuiz = ({
  questions,
  currentIndex,
  currentQuestion,
  userAnswers,
  submitted,
  showResult,
  selfEvaluations,
  needsSelfEval,
  answeredCount,
  canSubmit,
  finishing = false,
  exitLabel = '退出练习',
  handleAnswer,
  handleFillAnswer,
  toggleMultipleAnswer,
  submitAnswer,
  evaluateShortAnswer,
  prevQuestion,
  nextQuestion,
  finishPractice,
  restart,
  isCorrect,
}: SharedQuizProps) => {
  const [exitDialogOpen, setExitDialogOpen] = useState(false);
  const [earlyFinishOpen, setEarlyFinishOpen] = useState(false);

  // 含填空题时预热符号数学等价判分引擎（不进入首屏包）
  useEffect(() => {
    if (questions.some((q) => q.type === 'fill')) {
      void preloadMathEngine();
    }
  }, [questions]);

  // 键盘快捷键：数字/字母选答 + Enter 确认/下一题（输入框聚焦时不拦截字母数字）
  useEffect(() => {
    if (!currentQuestion) return;

    const handleKeyDown = (e: KeyboardEvent) => {
      if (exitDialogOpen || earlyFinishOpen) return;
      if (e.ctrlKey || e.metaKey || e.altKey || e.isComposing) return;

      const target = e.target as HTMLElement | null;
      const inInput =
        target &&
        (target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.tagName === 'SELECT' ||
          target.isContentEditable);

      if (e.key === 'Enter' || (e.key === ' ' && !inInput)) {
        if (e.key === 'Enter' && inInput && target.tagName === 'TEXTAREA') return;
        if (!submitted && canSubmit) {
          e.preventDefault();
          submitAnswer();
        } else if (e.key === 'Enter' && submitted && !needsSelfEval && !finishing) {
          e.preventDefault();
          nextQuestion();
        }
        return;
      }

      if (!inInput && e.key === 'ArrowLeft' && currentIndex > 0 && !finishing) {
        e.preventDefault();
        prevQuestion();
        return;
      }

      if (!inInput && e.key === 'ArrowRight' && submitted && !needsSelfEval && !finishing) {
        e.preventDefault();
        nextQuestion();
        return;
      }

      if (inInput || submitted) return;

      if (
        (currentQuestion.type === 'single' || currentQuestion.type === 'multiple') &&
        currentQuestion.options
      ) {
        const upper = e.key.toUpperCase();
        let idx = -1;
        if (/^[1-8]$/.test(e.key)) {
          idx = Number(e.key) - 1;
        } else if (/^[A-H]$/.test(upper)) {
          idx = upper.charCodeAt(0) - 65;
        }
        const opt = idx >= 0 ? currentQuestion.options[idx] : undefined;
        if (opt) {
          e.preventDefault();
          if (currentQuestion.type === 'multiple') {
            toggleMultipleAnswer(currentQuestion.id, opt.id);
          } else {
            handleAnswer(currentQuestion.id, opt.id);
          }
        }
      } else if (currentQuestion.type === 'boolean') {
        if (e.key === '1' || e.key.toLowerCase() === 't') {
          e.preventDefault();
          handleAnswer(currentQuestion.id, '正确');
        } else if (e.key === '2' || e.key.toLowerCase() === 'f') {
          e.preventDefault();
          handleAnswer(currentQuestion.id, '错误');
        }
      }
    };

    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [
    currentQuestion,
    currentIndex,
    submitted,
    canSubmit,
    needsSelfEval,
    finishing,
    exitDialogOpen,
    earlyFinishOpen,
    submitAnswer,
    prevQuestion,
    nextQuestion,
    handleAnswer,
    toggleMultipleAnswer,
  ]);

  if (!currentQuestion) return null;

  const blankCount =
    currentQuestion.type === 'fill'
      ? getEffectiveBlankCount(currentQuestion.content, currentQuestion.answer)
      : 0;
  const fillValues =
    currentQuestion.type === 'fill'
      ? normalizeFillAnswer(userAnswers[currentQuestion.id], blankCount)
      : [];
  const fillCorrectValues =
    currentQuestion.type === 'fill' ? normalizeFillAnswer(currentQuestion.answer, blankCount) : [];

  const isMultiple = currentQuestion.type === 'multiple';
  const isShort = currentQuestion.type === 'short';
  const shortEval = selfEvaluations[currentQuestion.id];

  return (
    <>
      <QuizShell
        current={currentIndex + 1}
        total={questions.length}
        answeredCount={answeredCount}
        headerActions={
          <>
            {answeredCount > 0 && currentIndex < questions.length - 1 && (
              <ActionButton
                variant="secondary"
                size="sm"
                icon={Flag}
                onClick={() => setEarlyFinishOpen(true)}
                disabled={finishing}
              >
                提前交卷 ({answeredCount})
              </ActionButton>
            )}
            <ActionButton
              variant="ghost"
              size="sm"
              icon={LogOut}
              onClick={() => setExitDialogOpen(true)}
              disabled={finishing}
            >
              {exitLabel}
            </ActionButton>
          </>
        }
        leftActions={
          <>
            <ActionButton
              variant="secondary"
              size="sm"
              icon={ChevronLeft}
              onClick={prevQuestion}
              disabled={currentIndex === 0 || finishing}
            >
              上一题
            </ActionButton>
            <span className="hidden text-xs text-gray-400 sm:inline">
              {currentQuestion.type === 'single' || currentQuestion.type === 'multiple'
                ? '快捷键：A-D / 1-4 选择，Space / Enter 确认，← / → 切题'
                : currentQuestion.type === 'boolean'
                  ? '快捷键：1 正确 / 2 错误，Space / Enter 确认，← / → 切题'
                  : 'Space 翻面 / Enter 确认，← / → 切题'}
            </span>
          </>
        }
        actions={
          !submitted ? (
            <ActionButton onClick={submitAnswer} disabled={!canSubmit}>
              {isShort ? '查看参考答案' : '确认答案'}
            </ActionButton>
          ) : (
            <ActionButton
              icon={ChevronRight}
              onClick={nextQuestion}
              disabled={needsSelfEval || finishing}
              loading={finishing}
            >
              {needsSelfEval
                ? '请先完成自评'
                : currentIndex < questions.length - 1
                  ? '下一题'
                  : '查看结果'}
            </ActionButton>
          )
        }
      >
        <AnimatePresence mode="wait">
          <motion.div
            key={currentQuestion.id}
            initial={{ opacity: 0, x: 18 }}
            animate={{ opacity: 1, x: 0 }}
            exit={{ opacity: 0, x: -18 }}
            className="space-y-6"
          >
            <div className="flex flex-wrap items-center gap-2.5">
              <TypeBadge type={currentQuestion.type} label={TYPE_LABELS[currentQuestion.type]} />
              {isMultiple && (
                <span className="text-xs font-medium text-gray-400">可选择多个选项</span>
              )}
            </div>

            <div className="text-lg font-semibold leading-8 text-gray-900 dark:text-white">
              <CodeAwareText text={currentQuestion.content} />
            </div>

            {(currentQuestion.type === 'single' || isMultiple) && currentQuestion.options && (
              <div className="space-y-3">
                {currentQuestion.options.map((option, index) => {
                  const optionLabel = String.fromCharCode(65 + index);
                  const isSelected = isMultiple
                    ? (Array.isArray(userAnswers[currentQuestion.id])
                        ? userAnswers[currentQuestion.id]
                        : []
                      ).includes(option.id)
                    : userAnswers[currentQuestion.id] === option.id;
                  const isCorrectOption = isMultiple
                    ? currentQuestion.answer.split('|').includes(option.id)
                    : currentQuestion.answer === option.id;

                  let state: AnswerCardState = isSelected ? 'selected' : 'default';
                  if (showResult) {
                    if (isCorrectOption) state = 'correct';
                    else if (isSelected && !isCorrectOption) state = 'wrong';
                  }

                  const isMissed = showResult && isMultiple && isCorrectOption && !isSelected;

                  return (
                    <AnswerOptionCard
                      key={option.id}
                      state={state}
                      onClick={() =>
                        isMultiple
                          ? toggleMultipleAnswer(currentQuestion.id, option.id)
                          : handleAnswer(currentQuestion.id, option.id)
                      }
                      disabled={submitted}
                    >
                      <div className="flex items-start gap-3">
                        <span
                          className={cn(
                            'inline-flex size-7 shrink-0 items-center justify-center border text-xs font-semibold',
                            isMultiple ? 'rounded-md' : 'rounded-full',
                            state === 'selected'
                              ? 'border-primary bg-primary text-primary-foreground'
                              : 'border-gray-200 bg-gray-50 text-gray-700 dark:border-gray-700 dark:bg-gray-800 dark:text-gray-200',
                          )}
                        >
                          {isMultiple && isSelected && !showResult ? (
                            <Check size={16} />
                          ) : (
                            optionLabel
                          )}
                        </span>
                        <CodeAwareText
                          text={option.text}
                          className="min-w-0 flex-1 bg-transparent p-0 text-current"
                        />
                        {isMissed && (
                          <span className="shrink-0 rounded-chip bg-amber-100 px-2 py-0.5 text-xs font-semibold text-amber-700 dark:bg-amber-900/40 dark:text-amber-300">
                            漏选
                          </span>
                        )}
                        {showResult && isCorrectOption && !isMissed && (
                          <CheckCircle className="shrink-0 text-green-500" size={20} />
                        )}
                        {showResult && isSelected && !isCorrectOption && (
                          <XCircle className="shrink-0 text-red-500" size={20} />
                        )}
                      </div>
                    </AnswerOptionCard>
                  );
                })}
              </div>
            )}

            {currentQuestion.type === 'boolean' && (
              <div className="grid gap-3 sm:grid-cols-2">
                {['正确', '错误'].map((option, idx) => {
                  const isSelected = userAnswers[currentQuestion.id] === option;
                  const isCorrectOption = currentQuestion.answer === option;
                  let state: AnswerCardState = isSelected ? 'selected' : 'default';
                  if (showResult) {
                    if (isCorrectOption) state = 'correct';
                    else if (isSelected && !isCorrectOption) state = 'wrong';
                  }
                  return (
                    <AnswerOptionCard
                      key={option}
                      state={state}
                      onClick={() => handleAnswer(currentQuestion.id, option)}
                      disabled={submitted}
                    >
                      <div className="flex items-center justify-between gap-2">
                        <span className="flex items-center gap-2.5 font-semibold">
                          <span className="inline-flex size-6 items-center justify-center rounded-full bg-gray-100 text-xs font-bold text-gray-500 dark:bg-gray-700 dark:text-gray-300">
                            {idx + 1}
                          </span>
                          {option}
                        </span>
                        {showResult && isCorrectOption && (
                          <CheckCircle className="shrink-0 text-green-500" size={18} />
                        )}
                        {showResult && isSelected && !isCorrectOption && (
                          <XCircle className="shrink-0 text-red-500" size={18} />
                        )}
                      </div>
                    </AnswerOptionCard>
                  );
                })}
              </div>
            )}

            {currentQuestion.type === 'fill' && (
              <div className="space-y-3">
                {Array.from({ length: blankCount }).map((_, index) => {
                  const userItem = (fillValues[index] || '').trim().toLowerCase();
                  const correctItem = (fillCorrectValues[index] || '').trim().toLowerCase();
                  const isBlankRight = showResult && userItem === correctItem;
                  const isBlankWrong = showResult && userItem !== correctItem;
                  return (
                    <div
                      key={index}
                      className="grid gap-2 sm:grid-cols-[84px_minmax(0,1fr)] sm:items-center"
                    >
                      <span className="text-sm font-semibold text-gray-500 dark:text-gray-400">
                        第 {index + 1} 空
                      </span>
                      <TextInput
                        value={fillValues[index] || ''}
                        onChange={(e) =>
                          handleFillAnswer(currentQuestion.id, blankCount, index, e.target.value)
                        }
                        disabled={submitted}
                        placeholder={`请输入第 ${index + 1} 空答案...`}
                        className={cn(
                          isBlankRight && 'border-green-400 dark:border-green-600',
                          isBlankWrong && 'border-red-400 dark:border-red-600',
                        )}
                      />
                    </div>
                  );
                })}
                {showResult && (
                  <AlertBanner type="success" title="参考答案">
                    {fillCorrectValues.map((a, i) => (
                      <p key={i}>
                        第 {i + 1} 空：{a || '（未设置）'}
                      </p>
                    ))}
                  </AlertBanner>
                )}
              </div>
            )}

            {isShort && (
              <div className="space-y-4">
                <TextareaInput
                  value={String(userAnswers[currentQuestion.id] || '')}
                  onChange={(e) => handleAnswer(currentQuestion.id, e.target.value)}
                  disabled={submitted}
                  placeholder="可先写出你的回答要点，或直接点击下方按钮对照参考答案自评..."
                  rows={5}
                />
                {showResult && (
                  <>
                    <AlertBanner type="success" title="参考答案">
                      <CodeAwareText
                        text={currentQuestion.answer || '本题暂未填写参考答案'}
                        className="bg-transparent p-0"
                      />
                    </AlertBanner>
                    <div className="rounded-2xl border border-gray-200 bg-gray-50/80 p-4 dark:border-gray-700 dark:bg-gray-800/60">
                      <p className="mb-3 text-sm font-semibold text-gray-700 dark:text-gray-200">
                        请对照参考答案进行自评（自评结果将计入正确率与错题本）：
                      </p>
                      <div className="flex flex-wrap gap-3">
                        <ActionButton
                          size="sm"
                          variant={shortEval === true ? 'success' : 'secondary'}
                          icon={ThumbsUp}
                          onClick={() => evaluateShortAnswer(currentQuestion.id, true)}
                        >
                          我答对了
                        </ActionButton>
                        <ActionButton
                          size="sm"
                          variant={shortEval === false ? 'danger' : 'secondary'}
                          icon={ThumbsDown}
                          onClick={() => evaluateShortAnswer(currentQuestion.id, false)}
                        >
                          我答错了
                        </ActionButton>
                      </div>
                    </div>
                  </>
                )}
              </div>
            )}

            {showResult && currentQuestion.analysis && (
              <AlertBanner type="info" title="解析">
                <CodeAwareText text={currentQuestion.analysis} className="bg-transparent p-0" />
              </AlertBanner>
            )}

            {showResult && (!isShort || shortEval !== undefined) && (
              <div className="flex items-center gap-2">
                {isCorrect(currentQuestion) ? (
                  <CheckCircle className="text-green-500" size={18} />
                ) : (
                  <XCircle className="text-red-500" size={18} />
                )}
                <span
                  className={cn(
                    'text-sm font-semibold',
                    isCorrect(currentQuestion)
                      ? 'text-green-600 dark:text-green-400'
                      : 'text-red-600 dark:text-red-400',
                  )}
                >
                  {isCorrect(currentQuestion)
                    ? isShort
                      ? '已标记为掌握'
                      : '回答正确'
                    : isShort
                      ? '已标记为未掌握（将加入错题本）'
                      : '回答错误'}
                </span>
              </div>
            )}
          </motion.div>
        </AnimatePresence>
      </QuizShell>

      <ConfirmDialog
        open={exitDialogOpen}
        onClose={() => setExitDialogOpen(false)}
        onConfirm={restart}
        title={exitLabel}
        message={
          answeredCount > 0
            ? `当前已作答 ${answeredCount} 题，直接退出将不会保存本次进度与错题记录。如需保留进度，可选择「提前交卷」。确定退出吗？`
            : '确定要退出当前练习吗？'
        }
        confirmText="确认退出"
        type="warning"
      />

      <ConfirmDialog
        open={earlyFinishOpen}
        onClose={() => setEarlyFinishOpen(false)}
        onConfirm={() => finishPractice(true)}
        title="提前交卷"
        message={`将仅针对已完成作答的 ${answeredCount} 道题目结算正确率，并同步更新练习记录与错题本。确定交卷吗？`}
        confirmText="确认交卷"
        type="primary"
        loading={finishing}
      />
    </>
  );
};

export default PracticeQuiz;
