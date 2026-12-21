//! The stack recommendation (decision 0005, M1.4): the versioned rules in
//! `templates/stack-rubric.yaml` turn a customer's answers to at most three
//! plain-language questions into exactly one recommendation, with a reason,
//! the monthly cost difference and the alternative. Rules, not a prompt:
//! the same answers always give the same result.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// The rubric shipped with this release.
pub const RUBRIC_YAML: &str = include_str!("../../../templates/stack-rubric.yaml");

/// Most questions the rubric may ask.
pub const MAX_QUESTIONS: usize = 3;

/// An answer to a question.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// Yes.
    Yes,
    /// No.
    No,
    /// Not sure.
    Unsure,
}

/// Swedish and English text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Text {
    /// Swedish.
    pub sv: String,
    /// English.
    pub en: String,
}

/// The one backend on the menu today.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Backend {
    /// Stack id, for example `rust-actix`.
    pub id: String,
    /// What the page says about it.
    pub note: Text,
}

/// A question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    /// Stable id.
    pub id: String,
    /// Asked only when these earlier answers were given.
    #[serde(default)]
    pub ask_if: BTreeMap<String, Answer>,
    /// The question.
    pub text: Text,
}

/// A menu option.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StackOption {
    /// `static` or `server` (the manifest's `web.kind`).
    pub web_kind: String,
    /// Plain-language name.
    pub name: Text,
    /// The technical name, shown only as a detail.
    pub detail: String,
    /// Extra monthly cost over the cheapest option, in US dollars.
    pub extra_monthly_cost_usd: u32,
}

/// A rule: when every listed answer matches, recommend this option.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// Answers that must all match (empty matches everything).
    pub when: BTreeMap<String, Answer>,
    /// The option id.
    pub recommend: String,
    /// The one-sentence reason.
    pub reason: Text,
}

/// An expected recommendation, shared with the evaluation suite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    /// The answers.
    pub answers: BTreeMap<String, Answer>,
    /// The expected option id.
    pub recommend: String,
    /// What kind of app this is.
    pub example: String,
}

/// The rubric.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rubric {
    /// Version, recorded with every project.
    pub version: u32,
    /// The backend.
    pub backend: Backend,
    /// The questions, in order.
    pub questions: Vec<Question>,
    /// The menu, by id.
    pub options: BTreeMap<String, StackOption>,
    /// The rules, in order.
    pub rules: Vec<Rule>,
    /// Expected recommendations.
    pub cases: Vec<Case>,
}

/// Why a rubric or a set of answers was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RubricError {
    /// The YAML does not parse into a rubric.
    #[error("the rubric does not parse")]
    Parse,
    /// The rubric breaks a rule of its own shape.
    #[error("invalid rubric: {0}")]
    Invalid(String),
    /// The answers do not fit the questions: one missing, one extra, or an
    /// unknown question.
    #[error("the answers do not fit the questions")]
    Answers,
}

/// The result: one option, why, what it costs extra and the alternative.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Recommendation {
    /// The rubric version used.
    pub rubric_version: u32,
    /// The recommended option id.
    pub recommended: String,
    /// The other option id.
    pub alternative: String,
    /// The one-sentence reason.
    pub reason: Text,
}

impl Rubric {
    /// Parse and check a rubric.
    ///
    /// # Errors
    /// [`RubricError::Parse`] or [`RubricError::Invalid`].
    pub fn parse(yaml: &str) -> Result<Self, RubricError> {
        let rubric: Self = serde_saphyr::from_str(yaml).map_err(|_| RubricError::Parse)?;
        rubric.check()?;
        Ok(rubric)
    }

    /// The rubric shipped with this release.
    ///
    /// # Errors
    /// As [`Rubric::parse`]; a test proves the shipped file is valid.
    pub fn shipped() -> Result<Self, RubricError> {
        Self::parse(RUBRIC_YAML)
    }

    fn check(&self) -> Result<(), RubricError> {
        let invalid = |why: &str| Err(RubricError::Invalid(why.to_owned()));
        if self.version == 0 {
            return invalid("version must be 1 or more");
        }
        if self.questions.is_empty() || self.questions.len() > MAX_QUESTIONS {
            return invalid("one to three questions");
        }
        let mut seen = BTreeSet::new();
        for q in &self.questions {
            // `ask_if` may only refer to earlier questions.
            if q.ask_if.keys().any(|k| !seen.contains(k)) {
                return invalid("ask_if must refer to an earlier question");
            }
            if !seen.insert(q.id.clone()) {
                return invalid("question ids must be unique");
            }
        }
        if self.options.len() != 2 {
            return invalid("the menu has exactly two frontend options");
        }
        if self
            .options
            .values()
            .any(|o| o.web_kind != "static" && o.web_kind != "server")
        {
            return invalid("web_kind is static or server");
        }
        for rule in &self.rules {
            if !self.options.contains_key(&rule.recommend) {
                return invalid("a rule recommends an unknown option");
            }
            if rule.when.keys().any(|k| !seen.contains(k)) {
                return invalid("a rule refers to an unknown question");
            }
        }
        if !self.rules.last().is_some_and(|r| r.when.is_empty()) {
            return invalid("the last rule must match every answer");
        }
        for case in &self.cases {
            if self.recommend(&case.answers)?.recommended != case.recommend {
                return Err(RubricError::Invalid(format!(
                    "case \"{}\" does not give {}",
                    case.example, case.recommend
                )));
            }
        }
        Ok(())
    }

    /// The questions to ask for the answers so far, in order.
    #[must_use]
    pub fn questions_for(&self, answers: &BTreeMap<String, Answer>) -> Vec<&Question> {
        self.questions
            .iter()
            .filter(|q| q.ask_if.iter().all(|(k, v)| answers.get(k) == Some(v)))
            .collect()
    }

    /// Exactly one recommendation for a complete set of answers: every
    /// question that is asked answered, nothing else.
    ///
    /// # Errors
    /// [`RubricError::Answers`] if the answers do not fit the questions.
    pub fn recommend(
        &self,
        answers: &BTreeMap<String, Answer>,
    ) -> Result<Recommendation, RubricError> {
        let asked: BTreeSet<&str> = self
            .questions_for(answers)
            .into_iter()
            .map(|q| q.id.as_str())
            .collect();
        let given: BTreeSet<&str> = answers.keys().map(String::as_str).collect();
        if asked != given {
            return Err(RubricError::Answers);
        }
        let rule = self
            .rules
            .iter()
            .find(|r| r.when.iter().all(|(k, v)| answers.get(k) == Some(v)))
            .ok_or_else(|| RubricError::Invalid("no rule matched".to_owned()))?;
        let alternative = self
            .options
            .keys()
            .find(|id| **id != rule.recommend)
            .cloned()
            .ok_or_else(|| RubricError::Invalid("no alternative".to_owned()))?;
        Ok(Recommendation {
            rubric_version: self.version,
            recommended: rule.recommend.clone(),
            alternative,
            reason: rule.reason.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answers(pairs: &[(&str, Answer)]) -> BTreeMap<String, Answer> {
        pairs.iter().map(|(k, v)| ((*k).to_owned(), *v)).collect()
    }

    /// Every partial assignment of answers to the rubric's questions,
    /// including questions left out.
    fn every_assignment(rubric: &Rubric) -> Vec<BTreeMap<String, Answer>> {
        let mut all = vec![BTreeMap::new()];
        for q in &rubric.questions {
            let mut next = Vec::new();
            for a in &all {
                next.push(a.clone());
                for answer in [Answer::Yes, Answer::No, Answer::Unsure] {
                    let mut with = a.clone();
                    with.insert(q.id.clone(), answer);
                    next.push(with);
                }
            }
            all = next;
        }
        all
    }

    #[test]
    fn the_shipped_rubric_is_valid_and_its_cases_hold() {
        let rubric = Rubric::shipped().expect("shipped rubric");
        assert_eq!(rubric.version, 1);
        assert!(rubric.questions.len() <= MAX_QUESTIONS);
        assert!(!rubric.cases.is_empty());
    }

    /// Property (exhaustive over the shipped rubric): every complete set of
    /// answers gives exactly one recommendation, on the menu, with the other
    /// option as the alternative; every incomplete or padded set is refused.
    #[test]
    fn every_answer_combination_gives_exactly_one_recommendation_on_the_menu() {
        let rubric = Rubric::shipped().expect("rubric");
        let mut complete = 0;
        for a in every_assignment(&rubric) {
            let asked: BTreeSet<String> = rubric
                .questions_for(&a)
                .iter()
                .map(|q| q.id.clone())
                .collect();
            let given: BTreeSet<String> = a.keys().cloned().collect();
            match rubric.recommend(&a) {
                Ok(r) => {
                    assert_eq!(asked, given, "{a:?}");
                    assert!(rubric.options.contains_key(&r.recommended));
                    assert!(rubric.options.contains_key(&r.alternative));
                    assert_ne!(r.recommended, r.alternative);
                    assert_eq!(rubric.recommend(&a), Ok(r), "deterministic");
                    complete += 1;
                }
                Err(e) => {
                    assert_eq!(e, RubricError::Answers, "{a:?}");
                    assert_ne!(asked, given, "{a:?}");
                }
            }
        }
        assert!(complete >= rubric.cases.len());
    }

    #[test]
    fn static_unless_public_pages_must_be_found() {
        let rubric = Rubric::shipped().expect("rubric");
        let pick = |a| rubric.recommend(&a).map(|r| r.recommended);
        assert_eq!(
            pick(answers(&[
                ("public_pages", Answer::Yes),
                ("findable", Answer::Yes)
            ])),
            Ok("server".to_owned())
        );
        assert_eq!(
            pick(answers(&[("public_pages", Answer::No)])),
            Ok("static".to_owned())
        );
        assert_eq!(
            pick(answers(&[("public_pages", Answer::Unsure)])),
            Ok("static".to_owned())
        );
        assert_eq!(
            pick(answers(&[
                ("public_pages", Answer::No),
                ("findable", Answer::Yes)
            ])),
            Err(RubricError::Answers),
            "an answer to a question that was not asked"
        );
        assert_eq!(
            pick(answers(&[("public_pages", Answer::Yes)])),
            Err(RubricError::Answers)
        );
        assert_eq!(
            pick(answers(&[("color", Answer::Yes)])),
            Err(RubricError::Answers)
        );
    }

    #[test]
    fn broken_rubrics_are_refused() {
        let good = RUBRIC_YAML;
        let broken = [
            good.replace("version: 1", "version: 0"),
            good.replace(
                "recommend: server\n    reason",
                "recommend: mobile\n    reason",
            ),
            good.replace("  - when: {}\n", "  - when: { public_pages: \"no\" }\n"),
            good.replace(
                "ask_if: { public_pages: \"yes\" }",
                "ask_if: { later: \"yes\" }",
            ),
            good.replace("web_kind: server", "web_kind: native"),
            good.replace(
                "recommend: server, example: \"a webshop\"",
                "recommend: static, example: \"a webshop\"",
            ),
            good.replace("version: 1", "version: 1\nunknown_field: true"),
            "not: [valid".to_owned(),
        ];
        for yaml in broken {
            assert!(Rubric::parse(&yaml).is_err(), "accepted:\n{yaml}");
        }
        let mut too_many = Rubric::shipped().expect("rubric");
        for i in 0..3 {
            let mut q = too_many.questions[0].clone();
            q.id = format!("extra{i}");
            too_many.questions.push(q);
        }
        assert!(too_many.check().is_err(), "more than three questions");
    }
}
