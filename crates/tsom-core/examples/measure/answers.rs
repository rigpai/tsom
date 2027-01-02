//! What the models answered, what a person thinks of it, and whether that passes the bar.

use std::error::Error;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::claims::{Claim, Written};
use crate::wording::{Change, Checked, Opinion, Ruling};

/// The models whose answers a folder can hold.
const MODELS: [&str; 3] = ["claude-haiku-5-5", "claude-opus-5-6", "claude-sonnet-5-6"];

/// The questions that the bar asks of each claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Question {
    /// Does the model find support?
    Support,
    /// Does it say "none" when no node holds the fact?
    Nothing,
}

/// All that one model answered.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Answers {
    pub model: String,
    /// How many claims each question is about, asked or not.
    pub support: usize,
    pub nothing: usize,
    pub input: u64,
    pub output: u64,
    pub answers: Vec<Answer>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Answer {
    pub question: Question,
    pub file: String,
    pub line: usize,
    pub sentence: String,
    pub milliseconds: u64,
    /// Why the model gave no answer that tsom can use. Such an answer is never good.
    pub failed: Option<String>,
    pub read: Vec<String>,
    pub picks: Vec<Pick>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pick {
    pub node: String,
    pub label: Option<String>,
    pub span: String,
    pub reason: String,
    /// Whether the claim quotes these words, so that no one has to read them.
    pub is_quoted: bool,
}

/// What a person said of one pick for one sentence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    pub sentence: String,
    pub node: String,
    pub span: String,
    pub would_cite: bool,
}

pub fn mark_of(marks: &[Mark], sentence: &str, pick: &Pick) -> Option<bool> {
    marks
        .iter()
        .find(|mark| mark.sentence == sentence && mark.node == pick.node && mark.span == pick.span)
        .map(|mark| mark.would_cite)
}

impl Answer {
    /// Whether it is good. There is no answer to that while a pick that could decide it is not read.
    pub fn is_good(&self, marks: &[Mark]) -> Option<bool> {
        if self.failed.is_some() {
            return Some(false);
        }
        if self.picks.is_empty() {
            return Some(self.question == Question::Nothing);
        }
        let opinions: Vec<Option<bool>> = self
            .picks
            .iter()
            .map(|pick| {
                pick.is_quoted
                    .then_some(true)
                    .or_else(|| mark_of(marks, &self.sentence, pick))
            })
            .collect();
        if opinions.contains(&Some(true)) {
            Some(true)
        } else if opinions.contains(&None) {
            None
        } else {
            Some(false)
        }
    }
}

/// How one question went.
#[derive(Debug, PartialEq, Eq)]
pub struct Count {
    pub good: usize,
    /// Not asked yet, or with a pick that no one has read.
    pub open: usize,
    pub all: usize,
    pub needed: usize,
}

impl Count {
    /// Nothing while the open ones could still change it.
    pub const fn passes(&self) -> Option<bool> {
        if self.good >= self.needed {
            Some(true)
        } else if self.good + self.open < self.needed {
            Some(false)
        } else {
            None
        }
    }
}

impl Answers {
    pub fn count(&self, question: Question, marks: &[Mark]) -> Count {
        let of_question = self.answers.iter().filter(|one| one.question == question);
        let opinions: Vec<Option<bool>> = of_question.map(|one| one.is_good(marks)).collect();
        let with = |opinion: Option<bool>| opinions.iter().filter(|one| **one == opinion).count();
        let (all, needed) = match question {
            Question::Support => (self.support, (3 * self.support).div_ceil(4)),
            Question::Nothing => (self.nothing, (2 * self.nothing).div_ceil(3)),
        };
        Count {
            good: with(Some(true)),
            open: all - with(Some(true)) - with(Some(false)),
            all,
            needed,
        }
    }

    /// The time that half of the answers took less than.
    pub fn middle_time(&self) -> Option<u64> {
        middle(self.answers.iter().map(|one| one.milliseconds).collect())
    }
}

/// The time that half of `times` are less than.
pub fn middle(mut times: Vec<u64>) -> Option<u64> {
    times.sort_unstable();
    times.get(times.len() / 2).copied()
}

/// The folder that holds the answers and the marks. Both hold text of the corpus.
pub struct Folder(PathBuf);

impl Folder {
    /// # Errors
    ///
    /// Returns an error when the folder cannot be made, or when it is in tsom's own repository.
    pub fn open(path: &Path) -> Result<Self, Box<dyn Error>> {
        let home = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()?;
        // Looked at before it is made, so that a refusal leaves nothing behind.
        let known = path.ancestors().find(|known| known.exists());
        let known = match known {
            Some(known) if known != Path::new("") => known.canonicalize()?,
            _ => std::env::current_dir()?,
        };
        if known.starts_with(&home) {
            return Err(
                "the answers hold text of the corpus, so they cannot be kept in tsom's repository"
                    .into(),
            );
        }
        fs::create_dir_all(path)?;
        Ok(Self(path.canonicalize()?))
    }

    pub fn answers(&self, model: &str) -> Result<Option<Answers>, Box<dyn Error>> {
        self.read(&format!("{model}.json"))
    }

    pub fn all_answers(&self) -> Result<Vec<Answers>, Box<dyn Error>> {
        self.of_each(|model| self.answers(model))
    }

    fn of_each<T>(
        &self,
        read: impl Fn(&str) -> Result<Option<T>, Box<dyn Error>>,
    ) -> Result<Vec<T>, Box<dyn Error>> {
        let mut all = Vec::new();
        for model in MODELS {
            all.extend(read(model)?);
        }
        if all.is_empty() {
            return Err(format!("{} holds no answers", self.0.display()).into());
        }
        Ok(all)
    }

    /// The sentences that were written for a trial, or nothing when the folder is about the claims of a work.
    pub fn written(&self) -> Result<Option<Vec<Claim>>, Box<dyn Error>> {
        let written: Option<Vec<Written>> = self.read("claims.json")?;
        Ok(written.map(|all| (1..).zip(all).map(|(line, one)| one.claim(line)).collect()))
    }

    /// The claims with one change each, which Claude drafted.
    pub fn changes(&self) -> Result<Vec<Change>, Box<dyn Error>> {
        let changes = self.read("changes.json")?;
        changes.ok_or_else(|| format!("{} holds no changes.json", self.0.display()).into())
    }

    pub fn rulings(&self) -> Result<Vec<Ruling>, Box<dyn Error>> {
        Ok(self.read("rulings.json")?.unwrap_or_default())
    }

    pub fn keep_rulings(&self, rulings: &[Ruling]) -> Result<(), Box<dyn Error>> {
        self.write("rulings.json", &rulings)
    }

    pub fn checked(&self, model: &str) -> Result<Option<Checked>, Box<dyn Error>> {
        self.read(&format!("wording-{model}.json"))
    }

    pub fn all_checked(&self) -> Result<Vec<Checked>, Box<dyn Error>> {
        self.of_each(|model| self.checked(model))
    }

    pub fn keep_checked(&self, checked: &Checked) -> Result<(), Box<dyn Error>> {
        self.write(&format!("wording-{}.json", checked.model), checked)
    }

    pub fn opinions(&self) -> Result<Vec<Opinion>, Box<dyn Error>> {
        Ok(self.read("opinions.json")?.unwrap_or_default())
    }

    pub fn keep_opinions(&self, opinions: &[Opinion]) -> Result<(), Box<dyn Error>> {
        self.write("opinions.json", &opinions)
    }

    pub fn keep_answers(&self, answers: &Answers) -> Result<(), Box<dyn Error>> {
        self.write(&format!("{}.json", answers.model), answers)
    }

    pub fn marks(&self) -> Result<Vec<Mark>, Box<dyn Error>> {
        Ok(self.read("marks.json")?.unwrap_or_default())
    }

    pub fn keep_marks(&self, marks: &[Mark]) -> Result<(), Box<dyn Error>> {
        self.write("marks.json", &marks)
    }

    fn read<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>, Box<dyn Error>> {
        let path = self.0.join(name);
        match fs::read(&path) {
            Ok(text) => serde_json::from_slice(&text)
                .map(Some)
                .map_err(|error| format!("{}: {error}", path.display()).into()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(format!("{}: {error}", path.display()).into()),
        }
    }

    /// Puts the whole file in place at once, because answers cost money and marks cost time.
    fn write<T: Serialize>(&self, name: &str, what: &T) -> Result<(), Box<dyn Error>> {
        let new = self.0.join(format!("{name}.new"));
        fs::write(&new, serde_json::to_vec_pretty(what)?)?;
        fs::rename(new, self.0.join(name))?;
        Ok(())
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn pick(span: &str) -> Pick {
        Pick {
            node: "a/one".to_owned(),
            label: None,
            span: span.to_owned(),
            reason: "SECRET REASON".to_owned(),
            is_quoted: false,
        }
    }

    pub fn answer(question: Question, sentence: &str, picks: &[&str]) -> Answer {
        Answer {
            question,
            file: "a.yml".to_owned(),
            line: 1,
            sentence: sentence.to_owned(),
            milliseconds: 1,
            failed: None,
            read: Vec::new(),
            picks: picks.iter().map(|span| pick(span)).collect(),
        }
    }

    pub fn mark(sentence: &str, span: &str, would_cite: bool) -> Mark {
        Mark {
            sentence: sentence.to_owned(),
            node: "a/one".to_owned(),
            span: span.to_owned(),
            would_cite,
        }
    }

    #[test]
    fn none_is_good_only_when_nothing_holds_the_fact() {
        assert_eq!(answer(Question::Nothing, "S", &[]).is_good(&[]), Some(true));
        assert_eq!(
            answer(Question::Support, "S", &[]).is_good(&[]),
            Some(false)
        );
    }

    #[test]
    fn a_failed_answer_is_never_good() {
        for question in [Question::Support, Question::Nothing] {
            let mut failed = answer(question, "S", &[]);
            failed.failed = Some("cut off".to_owned());
            assert_eq!(failed.is_good(&[]), Some(false));
        }
    }

    #[test]
    fn one_pick_that_a_person_would_cite_makes_an_answer_good() {
        let two = answer(Question::Support, "S", &["one", "two"]);
        assert_eq!(two.is_good(&[]), None);
        assert_eq!(two.is_good(&[mark("S", "one", false)]), None);
        assert_eq!(two.is_good(&[mark("S", "two", true)]), Some(true));
        let both = [mark("S", "one", false), mark("S", "two", false)];
        assert_eq!(two.is_good(&both), Some(false));
        // A mark is for one sentence.
        assert_eq!(two.is_good(&[mark("T", "two", true)]), None);
    }

    #[test]
    fn words_that_the_claim_quotes_need_no_mark() {
        let mut quoted = answer(Question::Support, "S", &["one", "two"]);
        quoted.picks[1].is_quoted = true;
        assert_eq!(quoted.is_good(&[]), Some(true));
    }

    #[test]
    fn the_bar_is_three_in_four_and_two_in_three() {
        let answers = Answers {
            support: 58,
            nothing: 39,
            ..Answers::default()
        };
        let needed = |question| answers.count(question, &[]).needed;
        assert_eq!(
            (needed(Question::Support), needed(Question::Nothing)),
            (44, 26)
        );
    }

    #[test]
    fn a_count_is_decided_only_when_the_open_ones_cannot_change_it() {
        let count = |good, open| {
            Count {
                good,
                open,
                all: 58,
                needed: 44,
            }
            .passes()
        };
        assert_eq!(count(44, 14), Some(true));
        assert_eq!(count(43, 1), None);
        assert_eq!(count(43, 0), Some(false));
        assert_eq!(count(20, 23), Some(false));
    }

    #[test]
    fn a_claim_that_was_not_asked_is_open() {
        let answers = Answers {
            support: 3,
            answers: vec![
                answer(Question::Support, "S", &[]),
                answer(Question::Nothing, "S", &[]),
            ],
            ..Answers::default()
        };
        let count = answers.count(Question::Support, &[]);
        assert_eq!((count.good, count.open), (0, 2));
    }

    #[test]
    fn answers_are_not_kept_in_this_repository() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("target-of-the-measure/deeper");
        assert!(Folder::open(&here).is_err());
        assert!(!here.exists());
        let elsewhere = tempfile::tempdir().unwrap();
        let folder = Folder::open(&elsewhere.path().join("new")).unwrap();
        assert!(folder.all_answers().is_err());
        folder.keep_marks(&[mark("S", "one", true)]).unwrap();
        assert_eq!(folder.marks().unwrap(), [mark("S", "one", true)]);
    }

    #[test]
    fn a_damaged_file_is_not_taken_for_an_empty_one() {
        let place = tempfile::tempdir().unwrap();
        fs::write(place.path().join("marks.json"), "[{").unwrap();
        assert!(Folder::open(place.path()).unwrap().marks().is_err());
    }
}
