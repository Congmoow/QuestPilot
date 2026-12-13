import { Play, RotateCcw } from 'lucide-react';
import { DuotoneBookBookmark } from '../components/MinimalIcons';
import { ActionButton, ResultSummary } from '../components/ui';
import WrongBookList from '../features/wrong-book/components/WrongBookList';
import WrongBookPractice from '../features/wrong-book/components/WrongBookPractice';
import { useWrongBook } from '../features/wrong-book/hooks/useWrongBook';

const WrongBook = () => {
  const state = useWrongBook();
  const { practiceResult, practicing, currentQuestion } = state;

  if (practiceResult) {
    return (
      <ResultSummary
        title="错题练习完成！"
        subtitle={`${state.currentBankName} · 累计答对达 ${state.threshold} 次的错题已自动移出`}
        icon={DuotoneBookBookmark}
        score={practiceResult.accuracy}
        stats={[
          {
            label: '总题数',
            value: practiceResult.total,
            className: 'bg-gray-50 text-gray-900 dark:bg-gray-800/70 dark:text-gray-100',
          },
          {
            label: '正确',
            value: practiceResult.correct,
            className: 'bg-green-50 text-green-700 dark:bg-green-950/40 dark:text-green-300',
          },
          {
            label: '错误',
            value: practiceResult.wrong,
            className: 'bg-red-50 text-red-700 dark:bg-red-950/40 dark:text-red-300',
          },
        ]}
        actions={
          <>
            <ActionButton variant="secondary" icon={RotateCcw} onClick={state.restart}>
              返回错题本
            </ActionButton>
            <ActionButton
              icon={Play}
              onClick={() => void state.startPractice()}
              loading={state.loading}
              disabled={state.loading || state.finishing}
            >
              再练一次
            </ActionButton>
          </>
        }
      />
    );
  }

  if (practicing && currentQuestion) {
    return (
      <WrongBookPractice
        questions={state.questions}
        currentIndex={state.currentIndex}
        currentQuestion={currentQuestion}
        userAnswers={state.userAnswers}
        submitted={state.submitted}
        showResult={state.showResult}
        selfEvaluations={state.selfEvaluations}
        needsSelfEval={state.needsSelfEval}
        answeredCount={state.answeredCount}
        canSubmit={state.canSubmit}
        finishing={state.finishing}
        handleAnswer={state.handleAnswer}
        handleFillAnswer={state.handleFillAnswer}
        toggleMultipleAnswer={state.toggleMultipleAnswer}
        submitAnswer={state.submitAnswer}
        evaluateShortAnswer={state.evaluateShortAnswer}
        prevQuestion={state.prevQuestion}
        nextQuestion={state.nextQuestion}
        finishPractice={state.finishPractice}
        restart={state.restart}
        isCorrect={state.isCorrect}
        hasApiKey={state.hasApiKey}
        aiGradingEnabled={state.aiGradingEnabled}
        setAiGradingEnabled={state.setAiGradingEnabled}
        aiGradings={state.aiGradings}
        hasPendingAiGrading={state.hasPendingAiGrading}
        triggerAiGrade={state.triggerAiGrade}
      />
    );
  }

  return (
    <WrongBookList
      banks={state.banks}
      bankNameMap={state.bankNameMap}
      threshold={state.threshold}
      selectedBankId={state.selectedBankId}
      setSelectedBankId={state.setSelectedBankId}
      practiceCountInput={state.practiceCountInput}
      setPracticeCountInput={state.setPracticeCountInput}
      normalizePracticeCountInput={state.normalizePracticeCountInput}
      searchKeyword={state.searchKeyword}
      setSearchKeyword={state.setSearchKeyword}
      items={state.items}
      total={state.total}
      totalPages={state.totalPages}
      page={state.page}
      loading={state.loading}
      loadError={state.loadError}
      removingId={state.removingId}
      clearDialogOpen={state.clearDialogOpen}
      setClearDialogOpen={state.setClearDialogOpen}
      currentBankName={state.currentBankName}
      loadItems={state.loadItems}
      startPractice={state.startPractice}
      handleRemoveItem={state.handleRemoveItem}
      handleClear={state.handleClear}
    />
  );
};

export default WrongBook;
