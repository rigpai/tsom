//! Measures whether a model finds the words that people chose (RFC-0001, "The bar for 3.1").
//!
//! `mise run measure` runs it. It reads the claims that a work of some corpus already cites, and asks for a suggestion for
//! each: once as it is, and once as if the corpus did not hold the nodes that the claim cites. What it prints holds text
//! of that corpus, so keep it out of this repository.
//!
//! Without the name of a model it asks none. It then says what the search finds alone, and what a run may cost.

use std::collections::BTreeSet;
use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use tsom_core::{Asker, Error, Model, NoAnswer, Spent, Suggestions};

const USAGE: &str = "\
Usage: mise run measure <root> <work> [<model> <dollars> [<characters>]]

  <root>        a checkout of a corpus that tsom is set up in
  <work>        a work in its tsom.toml
  <model>       opus, sonnet or haiku. It reads the key from its standard input, and it costs money
  <dollars>     where to stop. The few questions that are asked by then still finish, and cost a little more
  <characters>  the longest node that is read whole. The default is the engine's";

/// How many claims are asked about at the same time.
const AT_ONCE: usize = 4;

/// How long to wait when the provider says that it was asked too much, and how often. A new account may ask little in a
/// minute, and that says nothing of the model.
const PAUSE: Duration = Duration::from_secs(20);
const PAUSES: usize = 30;

/// The longest node for which no request can reach 100,000 tokens. Above that, Claude Haiku 5.5 costs five times as much.
const LONGEST_CHEAP: usize = 80_000;

/// What a model costs, in dollars for a million tokens in and out. Read in December 2026.
const fn price(model: Model, longest: Option<usize>) -> (f64, f64) {
    match model {
        Model::Opus => (4.0, 20.0),
        Model::Sonnet => (2.0, 10.0),
        Model::Haiku => match longest {
            // Some requests may be long, so this counts each as if it was.
            Some(longest) if longest > LONGEST_CHEAP => (0.5, 2.5),
            _ => (0.1, 0.5),
        },
    }
}

fn dollars(model: Model, longest: Option<usize>, spent: Spent) -> f64 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "a count of tokens is far below 2^52"
    )]
    let (input, output) = (spent.input as f64, spent.output as f64);
    let (for_input, for_output) = price(model, longest);
    (input * for_input + output * for_output) / 1_000_000.0
}

/// One claim that a person cited.
struct Cited {
    file: String,
    line: usize,
    sentence: String,
    nodes: Vec<String>,
    spans: Vec<String>,
}

impl Cited {
    fn holds(&self, node: &str) -> bool {
        self.nodes.iter().any(|cited| cited == node)
    }

    /// Whether `words` are a quotation of this claim, or hold one, or are a part of one.
    fn quotes(&self, words: &str) -> bool {
        let words = flat(words);
        self.spans
            .iter()
            .any(|span| words.contains(span.as_str()) || span.contains(&words))
    }
}

fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn cited(root: &Path, work: &str) -> Result<Vec<Cited>, Box<dyn std::error::Error>> {
    let project = tsom_core::open_project(root)?;
    let work = project
        .works
        .iter()
        .find(|known| known.name == work)
        .ok_or_else(|| format!("tsom.toml names no work `{work}`"))?;
    let mut all = Vec::new();
    for listed in &work.files {
        let document = tsom_core::read_document(root, &listed.file)?;
        for claim in document.claims {
            let nodes: BTreeSet<&str> = claim.anchors.iter().map(|a| a.node.as_str()).collect();
            // A claim of several paragraphs is looked for by its first.
            let sentence = claim.text.trim().split("\n\n").next().unwrap_or_default();
            if nodes.is_empty() || sentence.is_empty() {
                continue;
            }
            all.push(Cited {
                file: listed.file.clone(),
                line: claim.line,
                sentence: flat(sentence),
                nodes: nodes.into_iter().map(str::to_owned).collect(),
                spans: claim.anchors.iter().map(|a| flat(&a.span)).collect(),
            });
        }
    }
    Ok(all)
}

/// Calls `one` for each claim, a few at a time. The answers come in the order of the claims.
fn each<T: Send>(claims: &[Cited], one: impl Fn(&Cited) -> T + Sync) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let answers = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..AT_ONCE {
            scope.spawn(|| {
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    let Some(claim) = claims.get(at) else { break };
                    let answer = one(claim);
                    let mut answers = answers.lock().unwrap_or_else(PoisonError::into_inner);
                    answers.push((at, answer));
                }
            });
        }
    });
    let mut answers = answers.into_inner().unwrap_or_else(PoisonError::into_inner);
    answers.sort_by_key(|(at, _)| *at);
    answers.into_iter().map(|(_, answer)| answer).collect()
}

/// What the search finds with no model, and how much text a suggestion would send.
fn search_alone(root: &Path, claims: &[Cited]) -> Result<(), Error> {
    struct Found {
        /// The place of the first cited node.
        place: Option<usize>,
        is_quoted: bool,
        characters: usize,
    }
    let found = each(claims, |claim| {
        let hits = tsom_core::candidates(root, &claim.sentence)?;
        let place = hits.iter().position(|hit| claim.holds(&hit.node));
        let mut characters: usize = hits.iter().map(|hit| hit.snippet.len().min(4_000)).sum();
        for hit in hits.iter().take(3) {
            let node = tsom_core::read_node(root, &hit.node)?;
            let pieces = node.passages.iter().flat_map(|passage| &passage.pieces);
            let whole: usize = pieces.map(|piece| piece.text.len()).sum();
            characters += if whole > 40_000 {
                hit.snippet.len()
            } else {
                whole
            };
        }
        Ok(Found {
            place,
            is_quoted: hits.iter().any(|hit| {
                claim.holds(&hit.node)
                    && claim
                        .spans
                        .iter()
                        .any(|span| hit.snippet.contains(span.as_str()))
            }),
            characters,
        })
    });
    let found: Vec<Found> = found.into_iter().collect::<Result<_, Error>>()?;
    let within = |count: usize| {
        found
            .iter()
            .filter(|one| one.place.is_some_and(|place| place < count))
            .count()
    };
    println!("{} claims. With the search alone:", claims.len());
    println!(
        "  a cited node is first for {}, in the first three for {}, in the first ten for {}",
        within(1),
        within(3),
        within(10)
    );
    println!(
        "  a passage in the first ten holds a whole quotation for {}",
        found.iter().filter(|one| one.is_quoted).count()
    );
    // About three characters make a token, and some 600 tokens are the two tasks, their forms and the numbers.
    let characters: usize = found.iter().map(|one| one.characters).sum();
    let spent = Spent {
        input: 2 * (characters / 3 + 600 * found.len()) as u64,
        output: 2 * 600 * found.len() as u64,
    };
    println!(
        "Each model would be asked about each claim twice, for some {} tokens in and {} out. About:",
        spent.input, spent.output
    );
    for model in [Model::Opus, Model::Sonnet, Model::Haiku] {
        println!(
            "  {}: {:.2} dollars",
            model.id(),
            dollars(model, None, spent)
        );
    }
    Ok(())
}

/// What came of one question, and how long it took.
type Asked = Option<(Result<Suggestions, Error>, Duration)>;

fn ask_all(
    root: &Path,
    claims: &[Cited],
    model: Model,
    limit: f64,
    longest: Option<usize>,
) -> Result<(), Box<dyn std::error::Error>> {
    // Not from the environment, because yidam would get that too.
    let mut key = String::new();
    std::io::stdin().read_line(&mut key)?;
    // A wrong key shows here, before anything starts.
    Asker::new(&key, model)?;
    let spent = Mutex::new(Spent::default());
    let so_far = || *spent.lock().unwrap_or_else(PoisonError::into_inner);
    // No later question can do better with a key that is refused.
    let is_over = AtomicBool::new(false);
    let once = |claim: &Cited, without: &[String]| {
        let asker = Asker::new(&key, model)?;
        let asker = match longest {
            Some(longest) => asker.longest_node(longest),
            None => asker,
        };
        let answer = asker.suggest_without(root, &claim.file, &claim.sentence, without);
        let one = asker.spent();
        let mut spent = spent.lock().unwrap_or_else(PoisonError::into_inner);
        spent.input += one.input;
        spent.output += one.output;
        answer
    };
    let ask = |claim: &Cited, without: &[String]| -> Asked {
        let mut pauses = 0;
        loop {
            if is_over.load(Ordering::Relaxed) || dollars(model, longest, so_far()) >= limit {
                return None;
            }
            // Only the last try is timed, because the writer would not wait through the others.
            let start = Instant::now();
            let answer = once(claim, without);
            match &answer {
                Err(Error::NoSuggestion(NoAnswer::TooMuch | NoAnswer::Busy)) if pauses < PAUSES => {
                    pauses += 1;
                    thread::sleep(PAUSE);
                    continue;
                }
                Err(Error::NoSuggestion(NoAnswer::KeyRefused | NoAnswer::NoCredit)) => {
                    is_over.store(true, Ordering::Relaxed);
                }
                _ => {}
            }
            return Some((answer, start.elapsed()));
        }
    };
    let done = AtomicUsize::new(0);
    let answers: Vec<(Asked, Asked)> = each(claims, |claim| {
        let answers = (ask(claim, &[]), ask(claim, &claim.nodes));
        let done = done.fetch_add(1, Ordering::Relaxed) + 1;
        eprintln!(
            "{done} of {} claims, {:.2} dollars",
            claims.len(),
            dollars(model, longest, so_far())
        );
        answers
    });
    report(claims, &answers);
    let spent = so_far();
    println!(
        "\n{}: {} tokens in and {} out, {:.2} dollars",
        model.id(),
        spent.input,
        spent.output,
        dollars(model, longest, spent)
    );
    Ok(())
}

fn report(claims: &[Cited], answers: &[(Asked, Asked)]) {
    let [
        mut picked,
        mut read,
        mut quoted,
        mut none,
        mut failed,
        mut not_asked,
    ] = [0; 6];
    let mut times = Vec::new();
    for (claim, (with, without)) in claims.iter().zip(answers) {
        println!("\n{}:{} {}", claim.file, claim.line, claim.sentence);
        println!("  cited: {}", claim.nodes.join(", "));
        for (name, asked) in [("with them", with), ("without them", without)] {
            let Some((answer, time)) = asked else {
                not_asked += 1;
                continue;
            };
            let found = match answer {
                Ok(found) => found,
                Err(error) => {
                    failed += 1;
                    println!("  {name}: failed. {error}");
                    continue;
                }
            };
            times.push(*time);
            println!("  {name}: read {}", found.read.join(", "));
            for one in &found.passages {
                println!(
                    "    {}: {}\n      {}",
                    one.node,
                    flat(&one.span),
                    one.reason
                );
            }
            if name == "without them" {
                none += usize::from(found.passages.is_empty());
                continue;
            }
            picked += usize::from(found.passages.iter().any(|one| claim.holds(&one.node)));
            read += usize::from(found.read.iter().any(|node| claim.holds(node)));
            quoted += usize::from(
                found
                    .passages
                    .iter()
                    .any(|one| claim.holds(&one.node) && claim.quotes(&one.span)),
            );
        }
    }
    times.sort();
    println!("\nOf {} claims:", claims.len());
    println!("  a cited node is among the picks for {picked}");
    println!("  the first request named a cited node for {read}");
    println!("  a pick holds words that the claim quotes for {quoted}");
    println!("  with the cited nodes taken out, nothing was picked for {none}");
    println!(
        "  {failed} question(s) failed, and {not_asked} were not asked, because the money was spent or the key was refused"
    );
    if let Some(middle) = times.get(times.len() / 2) {
        println!(
            "  half of the answers took less than {:.1} seconds",
            middle.as_secs_f64()
        );
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("measure: {error}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    let [root, work, rest @ ..] = args else {
        return Err(USAGE.into());
    };
    let root: PathBuf = tsom_core::find_root(Path::new(root))?;
    let claims = cited(&root, work)?;
    let (model, limit, longest) = match rest {
        [] => return Ok(search_alone(&root, &claims)?),
        [model, limit] => (model, limit, None),
        [model, limit, longest] => (model, limit, Some(longest.parse()?)),
        _ => return Err(USAGE.into()),
    };
    let model = match *model {
        "opus" => Model::Opus,
        "sonnet" => Model::Sonnet,
        "haiku" => Model::Haiku,
        _ => return Err(USAGE.into()),
    };
    let limit: f64 = limit.parse()?;
    if !limit.is_finite() {
        return Err(USAGE.into());
    }
    ask_all(&root, &claims, model, limit, longest)
}
