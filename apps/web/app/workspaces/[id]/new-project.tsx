"use client";
// Create a project: a name, at most three plain-language questions, then one
// recommendation with its reason, the monthly cost difference and the
// alternative (decision 0005). The technical name is only a detail. The
// server computes the recommendation from the rubric.
import { useState, useTransition } from "react";

import type { AnswerValue, RecommendationView, RubricView } from "@/lib/api";
import { askedAnswers, questionsFor } from "@/lib/stack";
import type { Locale } from "@/lib/i18n";

import { createProject, recommendStack } from "../../actions";
import { field, label, muted, primary, secondary } from "../../ui";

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
  const answers3 = [
    ["yes", text.answerYes],
    ["no", text.answerNo],
    ["unsure", text.answerUnsure],
  ] as const;
  return (
    <div className="flex flex-col gap-5">
      <label className="flex flex-col gap-1.5">
        <span className={label}>{text.projectName}</span>
        <input
          name="name"
          required
          maxLength={100}
          value={name}
          onChange={(e) => setName(e.target.value)}
          className={field}
        />
      </label>
      {asked.map((q) => (
        <fieldset key={q.id} className="flex flex-col gap-2.5">
          <legend className="mb-2.5 text-sm font-medium text-ink">{q.text[locale]}</legend>
          <div className="flex flex-wrap gap-2">
            {answers3.map(([value, answerLabel]) => (
              <label
                key={value}
                className="flex cursor-pointer items-center gap-2 rounded-lg border border-line bg-paper px-3.5 py-2 text-sm hover:border-slate has-[:checked]:border-harbour has-[:checked]:bg-harbour-tint has-[:checked]:text-harbour-deep has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-offset-2 has-[:focus-visible]:outline-harbour"
              >
                <input
                  type="radio"
                  name={q.id}
                  value={value}
                  checked={answers[q.id] === value}
                  onChange={() => answer(q.id, value)}
                  className="accent-harbour"
                />
                {answerLabel}
              </label>
            ))}
          </div>
        </fieldset>
      ))}
      <p className={muted}>{rubric.backend.note[locale]}</p>
      {!recommendation && (
        <button
          type="button"
          className={`w-fit ${primary}`}
          disabled={!complete || pending}
          onClick={recommend}
        >
          {text.showRecommendation}
        </button>
      )}
      {recommendation && (
        <section
          aria-label={text.showRecommendation}
          className="flex flex-col gap-3 rounded-xl border border-harbour/30 bg-harbour-tint/60 p-5"
        >
          <p className="text-lg font-semibold text-harbour-deep">
            {fill(text.weRecommend, {
              name: option(recommendation.recommended)?.name[locale] ?? "",
            })}
          </p>
          <p className="text-ink">{recommendation.reason[locale]}</p>
          <p className="text-sm text-ink">
            {cost > 0
              ? fill(text.costMore, { amount: String(cost) })
              : cost < 0
                ? fill(text.costLess, { amount: String(-cost) })
                : text.costSame}
          </p>
          <p className="text-sm text-slate">
            {fill(text.theAlternative, {
              name: option(recommendation.alternative)?.name[locale] ?? "",
            })}
          </p>
          <p className="text-xs text-slate">
            {fill(text.technicalDetail, {
              detail: option(recommendation.recommended)?.detail ?? "",
            })}
          </p>
          <div className="flex flex-wrap gap-2 pt-1">
            <button
              type="button"
              className={primary}
              disabled={pending}
              onClick={() => create("recommended")}
            >
              {text.useRecommendation}
            </button>
            <button
              type="button"
              className={secondary}
              disabled={pending}
              onClick={() => create("alternative")}
            >
              {text.useAlternative}
            </button>
          </div>
        </section>
      )}
      {message && (
        <p role="alert" className="rounded-lg bg-danger-tint px-3 py-2 text-sm text-danger">
          {message}
        </p>
      )}
    </div>
  );
}
