import PracticeQuiz, { type SharedQuizProps } from '../../practice/components/PracticeQuiz';

const WrongBookPractice = (props: SharedQuizProps) => (
  <PracticeQuiz {...props} exitLabel="返回错题本" />
);

export default WrongBookPractice;
