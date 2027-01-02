//! Asks a model both questions, and keeps each answer as it comes.

use std::collections::BTreeSet;
use std::error::Error;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use tsom_core::{Asker, Hit, Model, NoAnswer, Spent, Suggestions, figures};

use crate::answers::{Answer, Answers, Folder, Pick, Question};
use crate::claims::Claim;

/// How many questions are asked at the same time.
const AT_ONCE: usize = 4;

/// How long to wait when the provider says that it was asked too much, and how often. A new account may ask little in a
/// minute, and that says nothing of the model.
const PAUSE: Duration = Duration::from_secs(20);
const PAUSES: usize = 30;

/// What a model costs, in dollars for a million tokens in and out. Read in December 2026.
const fn price(model: Model) -> (f64, f64) {
    match model {
        Model::Opus => (4.0, 20.0),
        Model::Sonnet => (2.0, 10.0),
        // It costs more above 100,000 tokens, and no request of the engine is that long.
        Model::Haiku => (0.1, 0.5),
    }
}

pub fn dollars(model: Model, spent: Spent) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "a count of tokens is far below 2^52"
    )]
    let (input, output) = (spent.input as f64, spent.output as f64);
    let (for_input, for_output) = price(model);
    (input * for_input + output * for_output) / 1_000_000.0
}

pub fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Calls `one` for each item, a few at a time. The answers come in the order of the items.
pub fn each<I: Sync, T: Send>(items: &[I], one: impl Fn(&I) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let answers = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..AT_ONCE {
            scope.spawn(|| {
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(at) else { break };
                    let answer = one(item);
                    lock(&answers).push((at, answer));
                }
            });
        }
    });
    let mut answers = answers.into_inner().unwrap_or_else(PoisonError::into_inner);
    answers.sort_by_key(|(at, _)| *at);
    answers.into_iter().map(|(_, answer)| answer).collect()
}

/// Both questions. The second is only about a claim with a telling figure.
pub fn questions(claims: &[Claim]) -> Vec<(Question, &Claim)> {
    let support = claims.iter().map(|claim| (Question::Support, claim));
    let telling = claims
        .iter()
        .filter(|claim| !claim.telling_figures().is_empty());
    support
        .chain(telling.map(|claim| (Question::Nothing, claim)))
        .collect()
}

/// What the corpus is asked to be without for a question, and what the search then finds.
pub fn ground(
    root: &Path,
    question: Question,
    claim: &Claim,
) -> Result<(Vec<String>, Vec<Hit>), tsom_core::Error> {
    let mut without = Vec::new();
    if question == Question::Nothing {
        without = claim.nodes();
    }
    let telling = claim.telling_figures();
    loop {
        let hits = tsom_core::candidates(root, &claim.sentence, &without)?;
        if question == Question::Support {
            return Ok((without, hits));
        }
        let known = without.len();
        for hit in &hits {
            if holds_one(&tsom_core::node_file(root, &hit.node)?, &telling) {
                without.push(hit.node.clone());
            }
        }
        if without.len() == known {
            return Ok((without, hits));
        }
    }
}

fn holds_one(text: &str, telling: &BTreeSet<String>) -> bool {
    figures(text).keys().any(|figure| telling.contains(figure))
}

/// All the text of a node that the second request could hold.
pub fn whole(root: &Path, node: &str) -> Result<String, tsom_core::Error> {
    let node = tsom_core::read_node(root, node)?;
    let pieces = node.passages.iter().map(|passage| {
        let texts = passage.pieces.iter().map(|piece| piece.text.as_str());
        texts.collect::<String>()
    });
    Ok(pieces.collect::<Vec<_>>().join("\n"))
}

/// What is left to ask. Answers that were paid for are not asked again.
fn left<'a>(
    known: &Answers,
    all: &[(Question, &'a Claim)],
) -> Result<Vec<(Question, &'a Claim)>, Box<dyn Error>> {
    let is_same = |answer: &Answer, (question, claim): &(Question, &Claim)| {
        answer.question == *question
            && answer.file == claim.file
            && answer.line == claim.line
            && answer.sentence == claim.sentence
    };
    if !known
        .answers
        .iter()
        .all(|answer| all.iter().any(|one| is_same(answer, one)))
    {
        return Err("the folder holds answers about other claims. Give another folder".into());
    }
    Ok(all
        .iter()
        .filter(|one| !known.answers.iter().any(|answer| is_same(answer, one)))
        .copied()
        .collect())
}

/// What to do with what came back for a question.
enum Outcome<T> {
    Keep(Result<T, NoAnswer>),
    /// It says nothing of the model, so the question stays open.
    Open,
    Wait,
    /// No later question can do better.
    Stop,
}

fn outcome<T>(answer: Result<T, tsom_core::Error>) -> Outcome<T> {
    match answer {
        Ok(found) => Outcome::Keep(Ok(found)),
        Err(tsom_core::Error::NoSuggestion(why) | tsom_core::Error::NotChecked(why)) => match why {
            NoAnswer::Declined | NoAnswer::CutOff | NoAnswer::WrongForm | NoAnswer::TooSlow => {
                Outcome::Keep(Err(why))
            }
            NoAnswer::TooMuch | NoAnswer::Busy => Outcome::Wait,
            NoAnswer::NoKey | NoAnswer::NotAKey | NoAnswer::KeyRefused | NoAnswer::NoCredit => {
                Outcome::Stop
            }
            NoAnswer::NotReached | NoAnswer::Refused(_) => Outcome::Open,
        },
        Err(_) => Outcome::Open,
    }
}

/// What a run cost, and what kept some questions open.
pub struct Run {
    spent: Spent,
    trouble: BTreeSet<String>,
}

impl Run {
    /// Says how it went.
    ///
    /// # Errors
    ///
    /// Returns what kept questions open, so that the command fails.
    pub fn tell(self, model: Model, answered: usize, all: usize) -> Result<(), Box<dyn Error>> {
        println!(
            "{} answered {answered} of {all} questions. This run cost {:.2} dollars.",
            model.id(),
            dollars(model, self.spent)
        );
        if answered < all {
            println!("The same command asks the others.");
        }
        if !self.trouble.is_empty() {
            let trouble: Vec<String> = self.trouble.into_iter().collect();
            return Err(trouble.join("\n").into());
        }
        Ok(())
    }
}

/// Asks about each item until `limit` dollars are spent.
///
/// `ready` gets what an item needs, and is not timed. `one` asks. `keep` gets the answer, how long it took, and what the
/// run has cost by then.
pub fn run<I: Sync, G, T>(
    model: Model,
    limit: f64,
    key: &str,
    items: &[I],
    ready: impl Fn(&I) -> Result<G, tsom_core::Error> + Sync,
    one: impl Fn(&Asker, &I, &G) -> Result<T, tsom_core::Error> + Sync,
    keep: impl Fn(&I, G, Result<T, NoAnswer>, Duration, Spent) -> Result<(), Box<dyn Error>> + Sync,
) -> Run {
    let spent = Mutex::new(Spent::default());
    let is_over = AtomicBool::new(false);
    let done = AtomicUsize::new(0);
    let trouble = Mutex::new(BTreeSet::new());
    let note = |text: String| {
        lock(&trouble).insert(text);
    };
    each(items, |item| {
        let may_go_on =
            || !is_over.load(Ordering::Relaxed) && dollars(model, *lock(&spent)) < limit;
        if !may_go_on() {
            return;
        }
        let ground = match ready(item) {
            Ok(ground) => ground,
            Err(error) => return note(error.to_string()),
        };
        for _ in 0..=PAUSES {
            if !may_go_on() {
                return;
            }
            // Only the last try is timed, because the writer would not wait through the others.
            let start = Instant::now();
            let asked = Asker::new(key, model).and_then(|asker| {
                let found = one(&asker, item, &ground);
                let cost = asker.spent();
                let mut total = lock(&spent);
                total.input += cost.input;
                total.output += cost.output;
                found
            });
            let time = start.elapsed();
            let why = asked.as_ref().err().map(ToString::to_string);
            match outcome(asked) {
                Outcome::Keep(found) => {
                    let by_then = *lock(&spent);
                    if let Err(error) = keep(item, ground, found, time, by_then) {
                        // An answer that cannot be kept is money lost, so no more are asked.
                        is_over.store(true, Ordering::Relaxed);
                        note(error.to_string());
                    }
                    let done = done.fetch_add(1, Ordering::Relaxed) + 1;
                    eprintln!(
                        "{done} of {} questions, {:.2} dollars",
                        items.len(),
                        dollars(model, *lock(&spent))
                    );
                    return;
                }
                Outcome::Wait => thread::sleep(PAUSE),
                Outcome::Open => return note(why.unwrap_or_default()),
                Outcome::Stop => {
                    is_over.store(true, Ordering::Relaxed);
                    return note(why.unwrap_or_default());
                }
            }
        }
        note("the provider was busy for too long".to_owned());
    });
    Run {
        spent: spent.into_inner().unwrap_or_else(PoisonError::into_inner),
        trouble: trouble.into_inner().unwrap_or_else(PoisonError::into_inner),
    }
}

fn answer(
    question: Question,
    claim: &Claim,
    found: Result<Suggestions, NoAnswer>,
    time: Duration,
) -> Answer {
    let (found, failed) = match found {
        Ok(found) => (Some(found), None),
        Err(why) => (None, Some(why.to_string())),
    };
    let (read, passages) =
        found.map_or_else(Default::default, |found| (found.read, found.passages));
    Answer {
        question,
        file: claim.file.clone(),
        line: claim.line,
        sentence: claim.sentence.clone(),
        milliseconds: u64::try_from(time.as_millis()).unwrap_or(u64::MAX),
        failed,
        read,
        picks: passages
            .into_iter()
            .map(|one| Pick {
                is_quoted: claim.is_quoted(&one.node, &one.span),
                node: one.node,
                label: one.label,
                span: one.span,
                reason: one.reason,
            })
            .collect(),
    }
}

/// Asks what is not answered yet, until `limit` dollars are spent.
pub fn ask(
    root: &Path,
    claims: &[Claim],
    model: Model,
    limit: f64,
    key: &str,
    folder: &Folder,
) -> Result<(), Box<dyn Error>> {
    // A wrong key shows here, before anything starts.
    Asker::new(key, model)?;
    let all = questions(claims);
    let mut known = folder.answers(model.id())?.unwrap_or_default();
    let left = left(&known, &all)?;
    model.id().clone_into(&mut known.model);
    known.support = claims.len();
    known.nothing = all.len() - claims.len();
    let before = Spent {
        input: known.input,
        output: known.output,
    };
    let known = Mutex::new(known);
    let run = run(
        model,
        limit,
        key,
        &left,
        |(question, claim)| Ok(ground(root, *question, claim)?.0),
        |asker, (_, claim), without| {
            asker.suggest_without(root, &claim.file, &claim.sentence, without)
        },
        |(question, claim), _, found, time, spent| {
            let mut known = lock(&known);
            // Answers can come here in another order than they were paid for.
            known.input = known.input.max(before.input + spent.input);
            known.output = known.output.max(before.output + spent.output);
            known.answers.push(answer(*question, claim, found, time));
            folder.keep_answers(&known)
        },
    );
    let answered = lock(&known).answers.len();
    run.tell(model, answered, all.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claim(line: usize, sentence: &str) -> Claim {
        Claim {
            file: "a.yml".to_owned(),
            line,
            sentence: sentence.to_owned(),
            quotes: vec![("a/one".to_owned(), "the words".to_owned())],
            rests_on: Vec::new(),
        }
    }

    fn none() -> Suggestions {
        Suggestions {
            passages: Vec::new(),
            read: Vec::new(),
            offered: 0,
            read_in_part: Vec::new(),
            withheld: Vec::new(),
        }
    }

    #[test]
    fn the_second_question_is_only_about_claims_with_a_telling_figure() {
        let claims = [claim(1, "It was 36.6%."), claim(2, "It was a fifth.")];
        let asked: Vec<(Question, usize)> = questions(&claims)
            .iter()
            .map(|(q, c)| (*q, c.line))
            .collect();
        assert_eq!(
            asked,
            [
                (Question::Support, 1),
                (Question::Support, 2),
                (Question::Nothing, 1)
            ]
        );
    }

    #[test]
    fn a_question_that_was_answered_is_not_paid_for_again() {
        let claims = [claim(1, "It was 36.6%."), claim(2, "It was a fifth.")];
        let all = questions(&claims);
        let mut known = Answers::default();
        known.answers.push(answer(
            Question::Support,
            &claims[0],
            Ok(none()),
            Duration::ZERO,
        ));
        let asked: Vec<(Question, usize)> = left(&known, &all)
            .unwrap()
            .iter()
            .map(|(q, c)| (*q, c.line))
            .collect();
        assert_eq!(asked, [(Question::Support, 2), (Question::Nothing, 1)]);
        let moved = [claim(1, "It was 37.1%.")];
        assert!(left(&known, &questions(&moved)).is_err());
    }

    #[test]
    fn only_what_the_model_did_counts_against_it() {
        let of = |why: NoAnswer| outcome::<()>(Err(why.into()));
        for why in [
            NoAnswer::Declined,
            NoAnswer::CutOff,
            NoAnswer::WrongForm,
            NoAnswer::TooSlow,
        ] {
            assert!(matches!(of(why), Outcome::Keep(Err(_))));
        }
        for why in [NoAnswer::TooMuch, NoAnswer::Busy] {
            assert!(matches!(of(why), Outcome::Wait));
        }
        for why in [
            NoAnswer::NoKey,
            NoAnswer::NotAKey,
            NoAnswer::KeyRefused,
            NoAnswer::NoCredit,
        ] {
            assert!(matches!(of(why), Outcome::Stop));
        }
        for why in [NoAnswer::NotReached, NoAnswer::Refused("no".to_owned())] {
            assert!(matches!(of(why), Outcome::Open));
        }
        assert!(matches!(outcome(Ok(none())), Outcome::Keep(Ok(_))));
    }

    #[test]
    fn a_node_holds_a_figure_however_it_is_written() {
        let telling = claim(1, "It holds $8,438,389.").telling_figures();
        assert!(holds_one("closed at 8438389", &telling));
        // A measure keeps its figure in a value of its own.
        assert!(holds_one("value: '8438389'\nunit: dollars", &telling));
        assert!(!holds_one("closed at 8,438,380 in 2025", &telling));
    }
}
