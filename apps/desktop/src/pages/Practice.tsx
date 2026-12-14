import { Play, RotateCcw } from 'lucide-react';
import { DuotoneTrophy } from '../components/MinimalIcons';
import { ActionButton, ResultSummary } from '../components/ui';
import BankSelector from '../features/practice/components/BankSelector';
import PracticeQuiz from '../features/practice/components/PracticeQuiz';
import { usePractice } from '../features/practice/hooks/usePractice';

const Practice = () => {
  const state = usePractice();
  const { practiceResult, practicing, currentQuestion, banks, selectedBankId } = state;

  if (practiceResult) {
    return (
      <ResultSummary
        title="练习完成！"
        subtitle={banks.find((b) => b.id === selectedBankId)?.name}
        icon={DuotoneTrophy}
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
              重新选择
            </ActionButton>
            <ActionButton
              icon={Play}
              onClick={() => void state.startPractice()}
              loading={state.loading}
              disabled={state.loading}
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
      <PracticeQuiz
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
        aiGradings={state.aiGradings}
        hasPendingAiGrading={state.hasPendingAiGrading}
        triggerAiGrade={state.triggerAiGrade}
      />
    );
  }

  return (
    <BankSelector
      banks={state.banks}
      selectedBankId={state.selectedBankId}
      practiceLimit={state.practiceLimit}
      setPracticeLimit={state.setPracticeLimit}
      practiceType={state.practiceType}
      setPracticeType={state.setPracticeType}
      hasApiKey={state.hasApiKey}
      aiGradingEnabled={state.aiGradingEnabled}
      setAiGradingEnabled={state.setAiGradingEnabled}
      loading={state.loading}
      onSelect={state.setSelectedBankId}
      onStart={(bankId) => {
        state.setSelectedBankId(bankId);
        void state.startPractice(bankId);
      }}
    />
  );
};

export default Practice;
