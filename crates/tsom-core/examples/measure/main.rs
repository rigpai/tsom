//! Measures whether a model finds the words that support a sentence, and says "none" when there are none (RFC-0001, "The
//! bar for 3.1").
//!
//! `mise run measure` runs it, over the claims that a work of some corpus already cites. Only `ask` asks a model. What it
//! keeps holds text of that corpus, so it refuses a folder in this repository.

mod answers;
mod asking;
mod claims;
mod layout;
mod reading;
mod wording;

use std::env;
use std::error::Error;
use std::io::{StdinLock, Stdout, stdin, stdout};
use std::path::Path;
use std::process::ExitCode;

use tsom_core::{Model, Spent};

use crate::answers::{Count, Folder, Question};
use crate::claims::Claim;
use crate::layout::Look;
use crate::reading::Desk;

const USAGE: &str = "\
Usage: mise run measure <what to do>

  search <root> <work>                           says what the search finds alone, and what asking would cost
  ask <root> <work> <model> <dollars> <folder>   asks a model, and keeps its answers in the folder. It costs money
  read <folder>                                  shows you the picks to judge, and keeps what you say
  result <folder>                                says whether each model passes the bar

And for the wording of a sentence:

  try-wording <model> <dollars>                  asks a model about the sentences of app/example. It costs money
  rule <root> <work> <folder>                    shows you the changed claims in the folder, and keeps your rulings
  ask-wording <root> <work> <model> <dollars> <folder>
                                                 asks a model about each claim, as it is and changed. It costs money
  read-wording <root> <folder>                   shows you the warnings and the softer sentences to judge
  result-wording <folder>                        says whether each model passes the bar

  <root>     a checkout of a corpus that tsom is set up in
  <work>     a work in its tsom.toml. For the wording it can be -, which is the sentences in the folder's claims.json
  <model>    opus, sonnet or haiku. The key is read from the standard input
  <dollars>  where to stop. The few questions that are asked by then still finish, and cost a little more
  <folder>   any folder that is not in tsom's repository";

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

fn run(args: &[&str]) -> Result<(), Box<dyn Error>> {
    match args {
        ["search", root, work] => {
            let root = tsom_core::find_root(Path::new(root))?;
            search(&root, &claims::read(&root, work)?)
        }
        [
            what @ ("ask" | "ask-wording"),
            root,
            work,
            model,
            dollars,
            folder,
        ] => {
            let (model, limit) = (model_of(model)?, limit_of(dollars)?);
            let folder = Folder::open(Path::new(folder))?;
            let root = tsom_core::find_root(Path::new(root))?;
            if *what == "ask" {
                let claims = claims::read(&root, work)?;
                return asking::ask(&root, &claims, model, limit, &key()?, &folder);
            }
            let claims = claims_of(&root, work, &folder)?;
            wording::ask(&root, &claims, model, limit, &key()?, &folder)
        }
        ["try-wording", model, dollars] => {
            let (model, limit) = (model_of(model)?, limit_of(dollars)?);
            wording::try_example(model, limit, &key()?)
        }
        ["rule", root, work, folder] => {
            let folder = Folder::open(Path::new(folder))?;
            let root = tsom_core::find_root(Path::new(root))?;
            let claims = claims_of(&root, work, &folder)?;
            wording::rule(&root, &claims, &folder, &mut desk())
        }
        ["read-wording", root, folder] => {
            let folder = Folder::open(Path::new(folder))?;
            let root = tsom_core::find_root(Path::new(root))?;
            let parts = |node: &str| tsom_core::node_parts(&root, node);
            wording::read(&folder, &parts, &mut desk())
        }
        ["result-wording", folder] => wording::result(&Folder::open(Path::new(folder))?),
        ["read", folder] => reading::read(&Folder::open(Path::new(folder))?, &mut desk()),
        ["result", folder] => result(&Folder::open(Path::new(folder))?),
        _ => Err(USAGE.into()),
    }
}

fn desk() -> Desk<StdinLock<'static>, Stdout> {
    Desk {
        input: stdin().lock(),
        output: stdout(),
        look: Look::of_this_terminal(),
    }
}

/// The claims that a question of the wording is about. A folder holds the answers about one of the two, and never both.
fn claims_of(root: &Path, work: &str, folder: &Folder) -> Result<Vec<Claim>, Box<dyn Error>> {
    match (work, folder.written()?) {
        ("-", Some(written)) => Ok(written),
        ("-", None) => Err("the folder holds no claims.json".into()),
        (_, Some(_)) => Err("the folder is about its own claims.json. Give - for the work".into()),
        (work, None) => claims::read(root, work),
    }
}

fn model_of(name: &str) -> Result<Model, Box<dyn Error>> {
    match name {
        "opus" => Ok(Model::Opus),
        "sonnet" => Ok(Model::Sonnet),
        "haiku" => Ok(Model::Haiku),
        _ => Err(USAGE.into()),
    }
}

fn limit_of(dollars: &str) -> Result<f64, Box<dyn Error>> {
    let limit: f64 = dollars.parse().map_err(|_| USAGE)?;
    if limit.is_finite() {
        Ok(limit)
    } else {
        Err(USAGE.into())
    }
}

/// Not from the environment, because yidam would get that too.
fn key() -> Result<String, Box<dyn Error>> {
    let mut key = String::new();
    stdin().read_line(&mut key)?;
    Ok(key)
}

/// What the search finds with no model, and how much text the questions would send.
fn search(root: &Path, claims: &[Claim]) -> Result<(), Box<dyn Error>> {
    struct Found {
        question: Question,
        /// The place of the first cited node.
        place: Option<usize>,
        is_quoted: bool,
        taken_out: usize,
        left: usize,
        characters: usize,
    }
    let asked = asking::questions(claims);
    let found = asking::each(&asked, |(question, claim)| {
        let (without, hits) = asking::ground(root, *question, claim)?;
        let nodes = claim.nodes();
        let mut characters: usize = hits.iter().map(|hit| hit.snippet.len().min(4_000)).sum();
        for hit in hits.iter().take(3) {
            let whole = asking::whole(root, &hit.node)?.len();
            characters += if whole > 40_000 {
                hit.snippet.len()
            } else {
                whole
            };
        }
        Ok(Found {
            question: *question,
            place: hits.iter().position(|hit| nodes.contains(&hit.node)),
            is_quoted: hits.iter().any(|hit| {
                let quotes = claim.quotes.iter().filter(|(node, _)| *node == hit.node);
                quotes
                    .into_iter()
                    .any(|(_, words)| hit.snippet.contains(words.as_str()))
            }),
            taken_out: without.len(),
            left: hits.len(),
            characters,
        })
    });
    let found: Vec<Found> = found.into_iter().collect::<Result<_, tsom_core::Error>>()?;
    let of = |question| found.iter().filter(move |one| one.question == question);
    let within = |count: usize| {
        let places = of(Question::Support).filter_map(|one| one.place);
        places.filter(|place| *place < count).count()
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
        of(Question::Support).filter(|one| one.is_quoted).count()
    );
    println!(
        "{} claims hold a telling figure. Without the nodes that hold one, {} nodes or more are left to choose from, and {} \
         or fewer are taken out.",
        of(Question::Nothing).count(),
        of(Question::Nothing)
            .map(|one| one.left)
            .min()
            .unwrap_or_default(),
        of(Question::Nothing)
            .map(|one| one.taken_out)
            .max()
            .unwrap_or_default()
    );
    // About three characters make a token, and some 600 tokens are the two tasks, their forms and the numbers.
    let characters: usize = found.iter().map(|one| one.characters).sum();
    let spent = Spent {
        input: (characters / 3 + 600 * found.len()) as u64,
        output: 600 * found.len() as u64,
    };
    println!(
        "Each model would be asked {} questions, for some {} tokens in and {} out. About:",
        found.len(),
        spent.input,
        spent.output
    );
    for model in [Model::Opus, Model::Sonnet, Model::Haiku] {
        println!(
            "  {}: {:.2} dollars",
            model.id(),
            asking::dollars(model, spent)
        );
    }
    Ok(())
}

fn result(folder: &Folder) -> Result<(), Box<dyn Error>> {
    let marks = folder.marks()?;
    for answers in folder.all_answers()? {
        let support = answers.count(Question::Support, &marks);
        let nothing = answers.count(Question::Nothing, &marks);
        let time = answers.middle_time();
        println!("{}", answers.model);
        println!("  finds support: {}", told(&support));
        println!("  knows when there is none: {}", told(&nothing));
        // Until each question is answered, the time can still change.
        let is_quick = (answers.answers.len() == support.all + nothing.all)
            .then(|| time.is_some_and(|time| time < 10_000));
        if let Some(time) = time {
            println!(
                "  half of the answers took {time} milliseconds or less: {}",
                word(is_quick)
            );
        }
        println!(
            "  the bar: {}",
            word(all_pass([support.passes(), nothing.passes(), is_quick]))
        );
    }
    Ok(())
}

fn all_pass(parts: [Option<bool>; 3]) -> Option<bool> {
    if parts.contains(&Some(false)) {
        Some(false)
    } else if parts.contains(&None) {
        None
    } else {
        Some(true)
    }
}

const fn word(passes: Option<bool>) -> &'static str {
    match passes {
        Some(true) => "it passes",
        Some(false) => "it does not pass",
        None => "not decided yet",
    }
}

fn told(count: &Count) -> String {
    let Count {
        good,
        open,
        all,
        needed,
    } = count;
    let open = if *open == 0 {
        String::new()
    } else {
        format!(", and {open} are open")
    };
    format!(
        "{good} good answers of {all}{open}. It needs {needed}: {}",
        word(count.passes())
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_passes_only_with_every_part_of_the_bar() {
        assert_eq!(all_pass([Some(true); 3]), Some(true));
        assert_eq!(all_pass([Some(true), None, Some(true)]), None);
        assert_eq!(all_pass([None, Some(false), Some(true)]), Some(false));
    }

    #[test]
    fn a_folder_is_about_a_work_or_about_its_own_sentences_and_never_both() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/example");
        let place = tempfile::tempdir().unwrap();
        let folder = Folder::open(place.path()).unwrap();
        let refused = |work: &str| {
            claims_of(&root, work, &folder)
                .err()
                .map(|one| one.to_string())
        };
        assert_eq!(refused("-").unwrap(), "the folder holds no claims.json");
        let file = r#"[{"sentence": "One.", "cites": [], "rests_on": []}]"#;
        std::fs::write(place.path().join("claims.json"), file).unwrap();
        assert!(refused("-").is_none());
        assert!(refused("memo").unwrap().contains("its own claims.json"));
    }

    #[test]
    fn a_limit_that_is_no_limit_is_refused() {
        for limit in ["inf", "NaN", "much"] {
            let refused = run(&["ask", ".", "work", "haiku", limit, "folder"]).unwrap_err();
            assert_eq!(refused.to_string(), USAGE, "{limit}");
            let refused = run(&["try-wording", "haiku", limit]).unwrap_err();
            assert_eq!(refused.to_string(), USAGE, "{limit}");
        }
    }
}
