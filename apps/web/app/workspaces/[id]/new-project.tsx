"use client";
// Create a project: a name, at most three plain-language questions, then one
// recommendation with its reason, the monthly cost difference and the
// alternative (decision 0005). The technical name is only a detail. The
// server computes the recommendation from the rubric.
import { useState, useTransition } from "react";

import type { AnswerValue, RecommendationView, RubricView } from "@/lib/api";
import { askedAnswers, questionsFor } from "@/lib/stack";
import type { Locale } from "@/lib/i18n";

import { button, input } from "../../action-form";
import { createProject, recommendStack } from "../../actions";

export type NewProjectText = Record<
  | "projectName"
  | "answerYes"
  | "answerNo"
  | "answerUnsure"
  | "showRecommendation"
  | "weRecommend"
  | "theAlternative"
  | "costMore"
  | "costLess"
  | "costSame"
  | "technicalDetail"
  | "useRecommendation"
  | "useAlternative",
  string
>;

const fill = (text: string, values: Record<string, string>) =>
  text.replace(/\{(\w+)\}/g, (m, k: string) => values[k] ?? m);

export function NewProject({
  workspace,
  rubric,
  locale,
  text,
}: {
  workspace: string;
  rubric: RubricView;
  locale: Locale;
  text: NewProjectText;
}) {
  const [name, setName] = useState("");
  const [answers, setAnswers] = useState<Record<string, AnswerValue>>({});
  const [recommendation, setRecommendation] = useState<RecommendationView | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [pending, start] = useTransition();
  const asked = questionsFor(rubric, answers);
  const complete = asked.every((q) => answers[q.id]) && name.trim().length > 0;

  const answer = (id: string, value: AnswerValue) => {
    setRecommendation(null);
    setAnswers((a) => askedAnswers(rubric, { ...a, [id]: value }));
  };
  const recommend = () =>
    start(async () => {
      setMessage(null);
      const result = await recommendStack(askedAnswers(rubric, answers));
      if (result.kind === "ok") setRecommendation(result.recommendation);
      else setMessage(result.message);
    });
  const create = (choice: "recommended" | "alternative") =>
    start(async () => {
      const failed = await createProject(workspace, name, askedAnswers(rubric, answers), choice);
      if (failed) {
        setMessage(failed.message);
      } else {
        setName("");
        setAnswers({});
        setRecommendation(null);
      }
    });

  const option = (id: string) => rubric.options[id];
  const cost = recommendation?.monthly_cost_difference_usd ?? 0;
  return (
    <div className="flex flex-col gap-4">
      <p className="text-neutral-700">{rubric.backend.note[locale]}</p>
      <label className="flex flex-col gap-1">
        <span>{text.projectName}</span>
        <input
          name="name"
          required
          maxLength={100}
          value={name}
          onChange={(e) => setName(e.target.value)}
          className={input}
        />
      </label>
      {asked.map((q) => (
        <fieldset key={q.id} className="flex flex-col gap-2">
          <legend className="mb-1">{q.text[locale]}</legend>
          <div className="flex gap-4">
            {(
              [
                ["yes", text.answerYes],
                ["no", text.answerNo],
                ["unsure", text.answerUnsure],
              ] as const
            ).map(([value, label]) => (
              <label key={value} className="flex items-center gap-1">
                <input
                  type="radio"
                  name={q.id}
                  value={value}
                  checked={answers[q.id] === value}
                  onChange={() => answer(q.id, value)}
                />
                {label}
              </label>
            ))}
          </div>
        </fieldset>
      ))}
      {!recommendation && (
        <button
          type="button"
          className={`w-fit ${button}`}
          disabled={!complete || pending}
          onClick={recommend}
        >
          {text.showRecommendation}
        </button>
      )}
      {recommendation && (
        <section
          aria-label={text.showRecommendation}
          className="flex flex-col gap-2 rounded border border-neutral-300 p-4"
        >
          <p className="font-semibold">
            {fill(text.weRecommend, {
              name: option(recommendation.recommended)?.name[locale] ?? "",
            })}
          </p>
          <p>{recommendation.reason[locale]}</p>
          <p>
            {cost > 0
              ? fill(text.costMore, { amount: String(cost) })
              : cost < 0
                ? fill(text.costLess, { amount: String(-cost) })
                : text.costSame}
          </p>
          <p className="text-sm text-neutral-600">
            {fill(text.technicalDetail, {
              detail: option(recommendation.recommended)?.detail ?? "",
            })}
          </p>
          <p>
            {fill(text.theAlternative, {
              name: option(recommendation.alternative)?.name[locale] ?? "",
            })}
          </p>
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              className={button}
              disabled={pending}
              onClick={() => create("recommended")}
            >
              {text.useRecommendation}
            </button>
            <button
              type="button"
              className="rounded border border-neutral-900 px-4 py-2 focus-visible:outline-2 focus-visible:outline-offset-2"
              disabled={pending}
              onClick={() => create("alternative")}
            >
              {text.useAlternative}
            </button>
          </div>
        </section>
      )}
      {message && <p role="alert">{message}</p>}
    </div>
  );
}
