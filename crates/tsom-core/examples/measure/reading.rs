//! Shows a person the picks that decide something, and keeps what they say. It names no model and shows no reason, because
//! either could sway them.

use std::error::Error;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufRead, Write};
use std::process::{Command, Stdio};

use crate::answers::{Answers, Folder, Mark, Pick, mark_of};
use crate::layout::{self, Look, Part, Words};

/// A place in a mixed order that is the same each time.
pub fn mixed(what: &[&str]) -> u64 {
    let mut hasher = DefaultHasher::new();
    what.hash(&mut hasher);
    hasher.finish()
}

/// The picks that no one has read, and that could still make an answer good. The sentences come in a mixed order that is
/// the same each time, and the picks of one sentence stand together.
fn unread<'a>(all: &'a [Answers], marks: &[Mark]) -> Vec<(&'a str, &'a Pick)> {
    let mut open: Vec<(&str, &Pick)> = Vec::new();
    for answer in all.iter().flat_map(|one| &one.answers) {
        if answer.is_good(marks).is_some() {
            continue;
        }
        for pick in &answer.picks {
            let is_known = mark_of(marks, &answer.sentence, pick).is_some()
                || open.iter().any(|(sentence, other)| {
                    *sentence == answer.sentence
                        && other.node == pick.node
                        && other.span == pick.span
                });
            if !is_known {
                open.push((&answer.sentence, pick));
            }
        }
    }
    open.sort_by_key(|(sentence, pick)| (mixed(&[sentence]), mixed(&[&pick.node, &pick.span])));
    open
}

/// The most that a person judges in one sitting. The owner could not compare well after 10 to 20.
const SITTING: usize = 10;

/// One thing to judge, and what is kept for each answer.
pub struct Card<T> {
    /// How many there are at most, with this one.
    pub left: usize,
    /// The words to judge, each part with its heading.
    pub judged: Vec<Part>,
    /// The words to look for in the node, which are marked.
    pub sought: Words,
    /// The few passages that bear on them.
    pub passages: Vec<Part>,
    /// All of each node, for the person who wants more.
    pub rest: Vec<Part>,
    pub question: &'static str,
    pub yes: T,
    pub no: T,
}

/// Where a person types, and where they read.
pub struct Desk<I, O> {
    pub input: I,
    pub output: O,
    pub look: Look,
}

impl<I: BufRead, O: Write> Desk<I, O> {
    /// The next line that is typed, or nothing at the end.
    fn typed(&mut self, question: &str) -> Result<Option<String>, Box<dyn Error>> {
        write!(self.output, "{question} ")?;
        self.output.flush()?;
        let mut line = String::new();
        let is_over = self.input.read_line(&mut line)? == 0;
        Ok((!is_over).then(|| line.trim().to_lowercase()))
    }

    fn show<T>(&mut self, card: &Card<T>, at: usize) -> Result<(), Box<dyn Error>> {
        let clear = if self.look.is_terminal {
            "\x1b[2J\x1b[H"
        } else {
            ""
        };
        let of = SITTING.min(at + card.left - 1);
        writeln!(
            self.output,
            "{clear}{at} of {of} in this sitting, and {} left in all\n\n{}",
            card.left,
            layout::page(&card.judged, &card.passages, &card.sought, self.look)
        )?;
        Ok(())
    }

    /// Opens the nodes in `less`, where `/` finds a word. Without a terminal it writes them out.
    fn show_rest<T>(&mut self, card: &Card<T>) -> Result<(), Box<dyn Error>> {
        let all = layout::whole(&card.rest, &card.sought, self.look);
        if !self.look.is_terminal {
            writeln!(self.output, "{all}")?;
            return Ok(());
        }
        let mut less = Command::new("less")
            .arg("-R")
            .stdin(Stdio::piped())
            .spawn()?;
        if let Some(mut pipe) = less.stdin.take() {
            // It fails when the person closes `less` before the end, and that is no fault.
            let _ = pipe.write_all(all.as_bytes());
        }
        less.wait()?;
        Ok(())
    }
}

/// Shows one card after another, and keeps each answer at once. `next` gives the first card that `known` leaves open.
pub fn go<T>(
    mut known: Vec<T>,
    next: impl Fn(&[T]) -> Option<Card<T>>,
    keep: impl Fn(&[T]) -> Result<(), Box<dyn Error>>,
    desk: &mut Desk<impl BufRead, impl Write>,
) -> Result<(), Box<dyn Error>> {
    let before = known.len();
    loop {
        let done = known.len() - before;
        let Some(card) = next(&known) else {
            writeln!(desk.output, "\nThere is nothing left to read.")?;
            return Ok(());
        };
        if done == SITTING {
            writeln!(
                desk.output,
                "\nThat is {SITTING}, and {} are left. Each answer is kept. Rest, and run it again to go on.",
                card.left
            )?;
            if desk
                .typed("b = back to the last one, Enter = stop")?
                .as_deref()
                == Some("b")
            {
                known.pop();
                keep(&known)?;
                continue;
            }
            return Ok(());
        }
        desk.show(&card, done + 1)?;
        let answer = loop {
            let question = format!(
                "{}\n[y = yes, n = no, m = more of the node, b = back, q = stop]",
                card.question
            );
            let Some(line) = desk.typed(&question)? else {
                return Ok(());
            };
            match line.as_str() {
                "y" => break Some(card.yes),
                "n" => break Some(card.no),
                "m" => {
                    desk.show_rest(&card)?;
                    desk.show(&card, done + 1)?;
                }
                "b" if done > 0 => break None,
                "b" => writeln!(desk.output, "This is the first one.")?,
                "q" => return Ok(()),
                _ => {}
            }
        };
        match answer {
            Some(answer) => known.push(answer),
            None => {
                known.pop();
            }
        }
        keep(&known)?;
    }
}

pub fn read(
    folder: &Folder,
    desk: &mut Desk<impl BufRead, impl Write>,
) -> Result<(), Box<dyn Error>> {
    let all = folder.all_answers()?;
    go(
        folder.marks()?,
        |marks: &[Mark]| {
            let open = unread(&all, marks);
            let (sentence, pick) = open.first()?;
            let mark = |would_cite| Mark {
                sentence: (*sentence).to_owned(),
                node: pick.node.clone(),
                span: pick.span.clone(),
                would_cite,
            };
            Some(Card {
                left: open.len(),
                judged: vec![("SENTENCE".to_owned(), (*sentence).to_owned())],
                sought: Words::of(sentence),
                passages: vec![(format!("PASSAGE, from {}", pick.node), pick.span.clone())],
                rest: vec![(format!("PASSAGE, from {}", pick.node), pick.span.clone())],
                question: "Would you cite this passage for the sentence, alone or beside another?",
                yes: mark(true),
                no: mark(false),
            })
        },
        |marks| folder.keep_marks(marks),
        desk,
    )
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::answers::Question;
    use crate::answers::tests::{answer, mark};

    /// A desk where `keys` are typed.
    pub fn desk(keys: &str) -> Desk<&[u8], Vec<u8>> {
        Desk {
            input: keys.as_bytes(),
            output: Vec::new(),
            look: Look {
                columns: 120,
                is_terminal: false,
            },
        }
    }

    impl Desk<&[u8], Vec<u8>> {
        pub fn seen(self) -> String {
            String::from_utf8(self.output).unwrap()
        }
    }

    fn of(answers: Vec<crate::answers::Answer>) -> Answers {
        Answers {
            model: "claude-sonnet-5-6".to_owned(),
            support: answers.len(),
            answers,
            ..Answers::default()
        }
    }

    /// Reads with what a person types, and gives what they saw and the marks that were kept.
    fn typed(answers: &Answers, keys: &str) -> (String, Vec<Mark>) {
        let place = tempfile::tempdir().unwrap();
        let folder = Folder::open(place.path()).unwrap();
        folder.keep_answers(answers).unwrap();
        let mut desk = desk(keys);
        read(&folder, &mut desk).unwrap();
        (desk.seen(), folder.marks().unwrap())
    }

    #[test]
    fn the_list_names_no_model_and_shows_no_reason() {
        let (seen, marks) = typed(&of(vec![answer(Question::Support, "S", &["one"])]), "y\n");
        assert!(seen.contains("one") && seen.contains("nothing left"));
        assert!(!seen.contains("SECRET") && !seen.to_lowercase().contains("claude"));
        assert_eq!(marks, [mark("S", "one", true)]);
    }

    #[test]
    fn a_pick_is_read_once_and_only_when_it_can_decide_something() {
        let same = [
            answer(Question::Support, "S", &["one"]),
            answer(Question::Nothing, "S", &["one"]),
        ];
        assert_eq!(typed(&of(same.to_vec()), "n\n").1.len(), 1);
        // After a yes, the other picks of that answer change nothing.
        let two = of(vec![answer(Question::Support, "S", &["one", "two"])]);
        assert_eq!(typed(&two, "y\ny\n").1.len(), 1);
        assert_eq!(typed(&two, "n\nn\n").1.len(), 2);
        let mut quoted = two;
        quoted.answers[0].picks[0].is_quoted = true;
        assert!(typed(&quoted, "y\n").1.is_empty());
    }

    #[test]
    fn a_mark_can_be_taken_back_and_another_key_marks_nothing() {
        let two = of(vec![answer(Question::Support, "S", &["one", "two"])]);
        let (_, marks) = typed(&two, "maybe\n\nn\nb\ny\n");
        assert_eq!(marks.len(), 1);
        assert!(marks[0].would_cite);
        let (seen, marks) = typed(&two, "b\nq\nn\n");
        assert!(seen.contains("the first one") && marks.is_empty());
    }

    #[test]
    fn the_picks_of_one_sentence_stand_together() {
        let all = [of(vec![
            answer(Question::Support, "S", &["one"]),
            answer(Question::Support, "T", &["one"]),
            answer(Question::Nothing, "S", &["two"]),
            answer(Question::Nothing, "T", &["two"]),
        ])];
        let order: Vec<&str> = unread(&all, &[])
            .iter()
            .map(|(sentence, _)| *sentence)
            .collect();
        assert!(order[0] == order[1] && order[2] == order[3] && order[1] != order[2]);
    }

    #[test]
    fn a_sitting_ends_after_ten_and_the_tenth_can_be_taken_back() {
        let spans: Vec<String> = (0..25).map(|at| format!("passage {at}")).collect();
        let spans: Vec<&str> = spans.iter().map(String::as_str).collect();
        let all = of(vec![answer(Question::Support, "S", &spans)]);
        let (seen, marks) = typed(&all, &"n\n".repeat(25));
        assert_eq!(marks.len(), 10);
        assert!(seen.contains("10 of 10 in this sitting, and 16 left in all"));
        assert!(seen.contains("That is 10, and 15 are left."));
        let (_, marks) = typed(&all, &format!("{}b\ny\n", "n\n".repeat(10)));
        assert!(marks.len() == 10 && marks[9].would_cite && !marks[8].would_cite);
        let few = of(vec![answer(Question::Support, "S", &spans[..3])]);
        assert!(
            typed(&few, "n\n")
                .0
                .contains("2 of 3 in this sitting, and 2 left in all")
        );
    }

    #[test]
    fn the_rest_of_a_node_is_one_key_away() {
        let card = |known: &[bool]| {
            known.is_empty().then(|| Card {
                left: 1,
                judged: vec![("S".to_owned(), "The bridge fell.".to_owned())],
                sought: Words::of("bridge"),
                passages: Vec::new(),
                rest: vec![("a/one".to_owned(), "No bridge is left.".to_owned())],
                question: "Is it?",
                yes: true,
                no: false,
            })
        };
        let see = |keys: &str| {
            let mut desk = desk(keys);
            go(Vec::new(), card, |_| Ok(()), &mut desk).unwrap();
            desk.seen()
        };
        assert!(!see("y\n").contains("is left"));
        let seen = see("m\ny\n");
        assert!(seen.contains("No *bridge* is left."));
        // The words to judge come back after it.
        assert!(seen.rfind("The bridge fell.") > seen.find("is left"));
    }
}
