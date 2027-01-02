//! Shows a person the picks that decide something, and keeps what they say. It names no model and shows no reason, because
//! either could sway them.

use std::error::Error;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufRead, Write};

use crate::answers::{Answers, Folder, Mark, Pick, mark_of};
use crate::claims::flat;

const WIDTH: usize = 96;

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

/// One thing to judge, and what is kept for each answer.
pub struct Card<T> {
    /// How many there are at most, with this one.
    pub left: usize,
    /// What the person sees, each part with its heading.
    pub parts: Vec<(String, String)>,
    pub question: &'static str,
    pub yes: T,
    pub no: T,
}

/// Shows one card after another, and keeps each answer at once. `next` gives the first card that `known` leaves open.
pub fn go<T>(
    mut known: Vec<T>,
    next: impl Fn(&[T]) -> Option<Card<T>>,
    keep: impl Fn(&[T]) -> Result<(), Box<dyn Error>>,
    mut input: impl BufRead,
    output: &mut impl Write,
) -> Result<(), Box<dyn Error>> {
    let before = known.len();
    writeln!(
        output,
        "y = yes, n = no, b = back to the last one, q = stop. Each answer is kept at once."
    )?;
    loop {
        let Some(card) = next(&known) else {
            writeln!(output, "\nThere is nothing left to read.")?;
            return Ok(());
        };
        writeln!(
            output,
            "\n{}\n{} left at most\n",
            "-".repeat(WIDTH),
            card.left
        )?;
        for (heading, text) in &card.parts {
            writeln!(output, "{heading}\n{}\n", wrapped(text))?;
        }
        let answer = loop {
            write!(output, "{} [y/n/b/q] ", card.question)?;
            output.flush()?;
            let mut line = String::new();
            if input.read_line(&mut line)? == 0 {
                return Ok(());
            }
            match line.trim().to_lowercase().as_str() {
                "y" => break Some(card.yes),
                "n" => break Some(card.no),
                "b" if known.len() > before => break None,
                "b" => writeln!(output, "This is the first one.")?,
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
    input: impl BufRead,
    mut output: impl Write,
) -> Result<(), Box<dyn Error>> {
    let all = folder.all_answers()?;
    writeln!(
        output,
        "Say of each passage whether you would cite it for the sentence, alone or beside another."
    )?;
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
                parts: vec![
                    ("SENTENCE".to_owned(), (*sentence).to_owned()),
                    (format!("PASSAGE, from {}", pick.node), pick.span.clone()),
                ],
                question: "Would you cite it?",
                yes: mark(true),
                no: mark(false),
            })
        },
        |marks| folder.keep_marks(marks),
        input,
        &mut output,
    )
}

/// An empty line in the text stays one.
fn wrapped(text: &str) -> String {
    let paragraphs: Vec<String> = text.split("\n\n").map(wrapped_paragraph).collect();
    paragraphs.join("\n\n")
}

fn wrapped_paragraph(text: &str) -> String {
    let mut lines = vec![String::new()];
    for word in flat(text).split(' ') {
        let line = lines.last().map_or(0, |line| line.chars().count());
        if line > 0 && line + 1 + word.chars().count() > WIDTH {
            lines.push(String::new());
        }
        if let Some(line) = lines.last_mut() {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
        .iter()
        .map(|line| format!("  {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::answers::Question;
    use crate::answers::tests::{answer, mark};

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
        let mut seen = Vec::new();
        read(&folder, keys.as_bytes(), &mut seen).unwrap();
        (String::from_utf8(seen).unwrap(), folder.marks().unwrap())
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
}
