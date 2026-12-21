import PracticeQuiz, { type SharedQuizProps } from '../../../entities/practice/PracticeQuiz';

const WrongBookPractice = (props: SharedQuizProps) => (
  <PracticeQuiz {...props} exitLabel="返回错题本" />
);

export default WrongBookPractice;
