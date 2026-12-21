// The rubric's question logic, shared by the server and the project form in
// the browser. No secrets, no calls: only which questions to show.
import type { AnswerValue, RubricView } from "@/lib/api";

/** The questions to ask for the answers so far (a question with `ask_if`
 * only when those answers were given), in order. */
export function questionsFor(
  rubric: RubricView,
  answers: Record<string, AnswerValue>,
): RubricView["questions"] {
  return rubric.questions.filter((q) =>
    Object.entries(q.ask_if ?? {}).every(([k, v]) => answers[k] === v),
  );
}

/** Only the answers to questions that are asked. */
export function askedAnswers(
  rubric: RubricView,
  answers: Record<string, AnswerValue>,
): Record<string, AnswerValue> {
  const asked = new Set(questionsFor(rubric, answers).map((q) => q.id));
  return Object.fromEntries(Object.entries(answers).filter(([k]) => asked.has(k)));
}
