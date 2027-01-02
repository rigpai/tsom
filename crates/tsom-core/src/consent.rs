//! The gate that every suggestion passes (RFC-0001, "How the key and the consent work").
//!
//! [`Suggester`] sends nothing of a project until the writer has read the notice and agreed. The consent is kept in the
//! app's own settings folder, with the words that the writer agreed to. So a notice that changes asks again.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::key::{KeyStore, PLACE};
use crate::private::may_send;
use crate::suggest::{CANDIDATES, PICKS};
use crate::{Asker, Checked, Cited, Error, Model, Suggestions};

const FILE: &str = "settings.json";

/// What the writer reads before they agree.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Notice {
    /// One paragraph each.
    pub says: Vec<String>,
    /// The pages that the notice rests on.
    pub links: Vec<Link>,
}

/// A page outside the app, for the writer's own browser.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Link {
    pub text: &'static str,
    pub address: &'static str,
}

/// What tsom sends, to whom, what it costs, and what the provider says that it does with it. A change to
/// these words asks every writer again.
#[must_use]
pub fn notice() -> Notice {
    let model = Model::default().name();
    Notice {
        says: vec![
            format!(
                "When you ask for a suggestion, tsom sends the sentence to Anthropic, for {model} to read. With it go the \
                 passages that yidam finds for it in your corpus, from {CANDIDATES} nodes at most. The model names up to \
                 {PICKS} of those nodes, and tsom then sends their text."
            ),
            "When you ask tsom to check the wording, it sends the sentence, and the whole text of each node that the \
             sentence cites, with what the node refuses."
                .to_owned(),
            "Nothing is sent before you ask. tsom adds no name of a file, a folder or a node. What \
             `.yidam/private-paths` names is never sent. Each request also says which kind of computer you use."
                .to_owned(),
            "Your account at Anthropic pays. A suggestion costs about 3 cents, and a check of the wording 1 to 3 cents. \
             When the cited nodes are long, a check costs more, and tsom first says how much."
                .to_owned(),
            "Anthropic says that it deletes what it gets within 30 days, with exceptions that it lists. It also says \
             that it trains no model on what it keeps without your permission."
                .to_owned(),
        ],
        links: vec![
            Link {
                text: "How long Anthropic keeps it",
                address: "https://privacy.claude.com/en/articles/7996866-how-long-do-you-store-my-organization-s-data",
            },
            Link {
                text: "What Anthropic does with what it keeps",
                address: "https://platform.claude.com/docs/en/manage-claude/api-and-data-retention",
            },
        ],
    }
}

/// The address of one link of the notice, by its place there.
///
/// # Errors
///
/// Returns an error when the notice has no such link.
pub fn address_of(at: usize) -> Result<&'static str, Error> {
    let link = notice().links.into_iter().nth(at);
    link.map(|link| link.address).ok_or(Error::NoLink(at))
}

/// How suggestions stand in one project. It says whether there is a key, and never holds one.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Setup {
    pub notice: Notice,
    /// Whether the writer agreed to this notice for this project.
    pub is_agreed: bool,
    /// Whether `tsom.toml` turns suggestions off for everyone.
    pub is_off: bool,
    /// Why no sentence of the open document can be sent, whatever the writer agrees to.
    pub stopped: Option<String>,
    pub has_key: bool,
    /// Where the key is kept.
    pub place: &'static str,
}

/// What the app keeps on this computer.
#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    /// The words of the notice that the writer agreed to, by the project's folder.
    #[serde(default)]
    agreed: BTreeMap<String, String>,
}

type Connect = dyn Fn(&str) -> Result<Asker, Error> + Send + Sync;

/// Asks a model for a writer who agreed to it, with the key that they gave.
pub struct Suggester {
    folder: PathBuf,
    keys: KeyStore,
    connect: Box<Connect>,
}

impl Suggester {
    /// `folder` is the app's own settings folder. It need not exist.
    #[must_use]
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            keys: KeyStore::of_the_system(),
            connect: Box::new(|key| Asker::new(key, Model::default())),
        }
    }

    /// Says how suggestions stand in a project, and for its open document if there is one. This sends nothing.
    ///
    /// # Errors
    ///
    /// Returns an error when the settings cannot be read, and when the system's key store does not answer.
    pub fn setup(&self, root: &Path, file: Option<&str>) -> Result<Setup, Error> {
        let refused = may_send(root, file).err();
        Ok(Setup {
            notice: notice(),
            is_agreed: self.is_agreed(root)?,
            is_off: matches!(refused, Some(Error::SuggestionsOff)),
            stopped: refused.map(|error| error.to_string()),
            has_key: self.keys.holds_one()?,
            place: PLACE,
        })
    }

    /// Keeps the writer's answer to the notice, for this project.
    ///
    /// # Errors
    ///
    /// Returns an error when the settings cannot be read or written. It also does when the writer agrees and the
    /// project's `tsom.toml` turns suggestions off.
    pub fn agree(&self, root: &Path, is_agreed: bool) -> Result<(), Error> {
        let mut settings = self.settings()?;
        let project = name_of(root)?;
        if is_agreed {
            if let Err(Error::SuggestionsOff) = may_send(root, None) {
                return Err(Error::SuggestionsOff);
            }
            settings.agreed.insert(project, words_of(&notice()));
        } else {
            settings.agreed.remove(&project);
        }
        self.write(&settings)
    }

    /// Keeps `key` in the system's store, in place of the one before it. This sends nothing.
    ///
    /// # Errors
    ///
    /// Returns an error when `key` cannot be a key, and when the store does not take it.
    pub fn keep_key(&self, key: &str) -> Result<(), Error> {
        let key = key.trim();
        (self.connect)(key).map_err(about_the_key)?;
        self.keys.keep(key)
    }

    /// Takes the key out of the system's store. It still works at the provider.
    ///
    /// # Errors
    ///
    /// Returns an error when the store refuses.
    pub fn take_key_away(&self) -> Result<(), Error> {
        self.keys.take_away()
    }

    /// Asks the provider whether the key may ask the model. This sends nothing of a project, so it needs no consent.
    ///
    /// # Errors
    ///
    /// Returns an error when there is no key, and when the provider does not take it or cannot be reached.
    pub fn test_key(&self) -> Result<(), Error> {
        let ask = || (self.connect)(&self.keys.read()?)?.test_key();
        ask().map_err(about_the_key)
    }

    /// Asks which words of the corpus support `sentence`, which stands in `file`.
    ///
    /// # Errors
    ///
    /// Returns an error, and sends nothing, when the project does not let the file be sent, when the writer has not
    /// agreed, and when there is no key. It also gives the errors of [`Asker::suggest`].
    pub fn suggest(&self, root: &Path, file: &str, sentence: &str) -> Result<Suggestions, Error> {
        self.asker(root, file)?.suggest(root, file, sentence)
    }

    /// Asks whether `sentence`, which stands in `file`, says more than the nodes that it cites. When those are long, it
    /// gives the cost and sends nothing, until `cents` is as much as that.
    ///
    /// # Errors
    ///
    /// Returns an error, and sends nothing, when [`Self::suggest`] would. It also gives the errors of
    /// [`Asker::check_wording`].
    pub fn check_wording(
        &self,
        root: &Path,
        file: &str,
        sentence: &str,
        cited: &[Cited],
        cents: Option<usize>,
    ) -> Result<Checked, Error> {
        let asker = self.asker(root, file).map_err(|error| match error {
            Error::NoSuggestion(reason) => Error::NotChecked(reason),
            other => other,
        })?;
        asker.check_wording_for(root, file, sentence, cited, cents)
    }

    /// The gate. What the project says comes first, then the writer's consent, and then the key.
    fn asker(&self, root: &Path, file: &str) -> Result<Asker, Error> {
        may_send(root, Some(file))?;
        if !self.is_agreed(root)? {
            return Err(Error::NotAgreed);
        }
        (self.connect)(&self.keys.read()?)
    }

    fn is_agreed(&self, root: &Path) -> Result<bool, Error> {
        let settings = self.settings()?;
        Ok(settings.agreed.get(&name_of(root)?) == Some(&words_of(&notice())))
    }

    fn settings(&self) -> Result<Settings, Error> {
        let path = self.folder.join(FILE);
        match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).map_err(|error| Error::load(&path, error)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Settings::default()),
            Err(error) => Err(Error::read(&path, error)),
        }
    }

    /// Writes the settings in one step. A computer that stops halfway leaves the old ones.
    fn write(&self, settings: &Settings) -> Result<(), Error> {
        let path = self.folder.join(FILE);
        let draft = self.folder.join("settings.draft");
        let text = serde_json::to_string_pretty(settings).map_err(std::io::Error::from);
        text.and_then(|text| {
            fs::create_dir_all(&self.folder)?;
            let mut file = File::create(&draft)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            fs::rename(&draft, &path)
        })
        .map_err(|source| Error::write(&path, source))
    }
}

/// The project's folder, as the settings name it.
fn name_of(root: &Path) -> Result<String, Error> {
    let real = root
        .canonicalize()
        .map_err(|source| Error::read(root, source))?;
    // Two names that are not text could look the same, and one consent would then count for both.
    real.to_str()
        .map(str::to_owned)
        .ok_or_else(|| Error::read(root, ErrorKind::InvalidFilename.into()))
}

/// The same reason, without the words that there is no suggestion.
fn about_the_key(error: Error) -> Error {
    match error {
        Error::NoSuggestion(reason) => Error::Key(reason),
        other => other,
    }
}

fn words_of(notice: &Notice) -> String {
    notice.says.join("\n")
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use anthropic::transport::TransportError;
    use anthropic::transport::mock::MockHttpClient;
    use anthropic::types::shared::ErrorType;
    use keyring_core::mock;
    use serde_json::{Value, json};

    use super::*;
    use crate::NoAnswer;

    const KEY: &str = "sk-ant-made-up";

    /// A project, the app's settings folder, and a provider that counts what it gets.
    struct Stage {
        root: tempfile::TempDir,
        settings: tempfile::TempDir,
        api: Arc<MockHttpClient>,
        suggester: Suggester,
    }

    impl Stage {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let settings = tempfile::tempdir().unwrap();
            let api = Arc::new(MockHttpClient::new());
            let suggester = on(&settings, KeyStore::of(mock::Store::new().unwrap()), &api);
            let stage = Self {
                root,
                settings,
                api,
                suggester,
            };
            stage.write("tsom.toml", "[work.memo]\nfiles = ['memo/*.md']\n");
            stage.write("memo/a.md", "The river fell.\n");
            stage.write(".yidam/corpus", "");
            stage
        }

        fn write(&self, file: &str, text: &str) {
            let file = self.root.path().join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }

        fn agree(&self) {
            self.suggester.agree(self.root.path(), true).unwrap();
        }

        fn setup(&self) -> Setup {
            self.suggester
                .setup(self.root.path(), Some("memo/a.md"))
                .unwrap()
        }

        fn check(&self) -> Result<Checked, Error> {
            let cited = [Cited {
                node: "reach/lower".to_owned(),
                span: "It fell.".to_owned(),
            }];
            let (root, sentence) = (self.root.path(), "The river fell.");
            self.suggester
                .check_wording(root, "memo/a.md", sentence, &cited, Some(100))
        }

        /// The reason for no suggestion, which is also the one for no check of the wording. It fails the test when
        /// anything was sent.
        fn refusal(&self) -> Error {
            let asked = self
                .suggester
                .suggest(self.root.path(), "memo/a.md", "The river fell.");
            let (error, other) = (asked.unwrap_err(), self.check().unwrap_err());
            assert!(self.api.requests().is_empty(), "something was sent");
            let bare = |error: &Error| match error {
                Error::NoSuggestion(reason) | Error::NotChecked(reason) => reason.to_string(),
                other => other.to_string(),
            };
            assert_eq!(bare(&error), bare(&other));
            assert!(!matches!(other, Error::NoSuggestion(_)), "{other}");
            error
        }
    }

    fn on(settings: &tempfile::TempDir, keys: KeyStore, api: &Arc<MockHttpClient>) -> Suggester {
        let api = api.clone();
        Suggester {
            // It need not exist.
            folder: settings.path().join("ai.rigp.tsom"),
            keys,
            connect: Box::new(move |key| {
                // The real one looks at the key too.
                Asker::new(key, Model::default())?;
                Asker::with(api.client(), Model::default())
            }),
        }
    }

    #[test]
    fn with_no_consent_nothing_is_sent() {
        let stage = Stage::new();
        stage.suggester.keep_key(KEY).unwrap();
        assert!(!stage.setup().is_agreed);
        assert!(matches!(stage.refusal(), Error::NotAgreed));
        // A consent that was taken back is none.
        stage.agree();
        assert!(stage.setup().is_agreed);
        stage.suggester.agree(stage.root.path(), false).unwrap();
        assert!(!stage.setup().is_agreed);
        assert!(matches!(stage.refusal(), Error::NotAgreed));
    }

    #[cfg(unix)]
    #[test]
    fn with_consent_and_a_key_the_model_is_asked() {
        use anthropic::types::messages::Message;
        use std::os::unix::fs::PermissionsExt;

        let stage = Stage::new();
        let hit = json!({ "id": "reach/lower", "label": "Lower", "path": "corpus/a.yml", "text": "It fell." });
        let found = json!({ "format_version": "1", "absence": null, "results": [hit] });
        stage.write(".yidam/bin/yidam", &format!("#!/bin/sh\necho '{found}'\n"));
        let yidam = stage.root.path().join(".yidam/bin/yidam");
        fs::set_permissions(yidam, fs::Permissions::from_mode(0o755)).unwrap();
        stage.suggester.keep_key(KEY).unwrap();
        stage.agree();
        stage
            .api
            .push_message(Message::mock(json!({ "passages": [] }).to_string()));
        let asked = stage
            .suggester
            .suggest(stage.root.path(), "memo/a.md", "The river fell.");
        assert!(asked.unwrap().passages.is_empty());
        assert_eq!(stage.api.requests().len(), 1);
        let node =
            json!({ "format_version": "1", "label": "Lower", "content": "description: It fell." });
        stage.write(".yidam/bin/yidam", &format!("#!/bin/sh\necho '{node}'\n"));
        let fits = json!({ "says_more": false, "words": [], "reason": "", "softer": "" });
        stage.api.push_message(Message::mock(fits.to_string()));
        let Checked::Answer(wording) = stage.check().unwrap() else {
            panic!("a short node needs no yes to its cost");
        };
        assert_eq!(wording.read, ["reach/lower"]);
        assert_eq!(stage.api.requests().len(), 2);
    }

    #[test]
    fn a_consent_is_for_one_project() {
        let (one, other) = (Stage::new(), Stage::new());
        one.agree();
        let setup = one.suggester.setup(other.root.path(), None).unwrap();
        assert!(!setup.is_agreed);
        // The same folder by another way is the same project.
        let same = one.root.path().join("memo/..");
        assert!(one.suggester.setup(&same, None).unwrap().is_agreed);
    }

    #[test]
    fn a_consent_to_other_words_does_not_count() {
        let stage = Stage::new();
        stage.suggester.keep_key(KEY).unwrap();
        stage.agree();
        let file = stage.suggester.folder.join(FILE);
        let text = fs::read_to_string(&file).unwrap();
        let older = text.replace("3 cents", "2 cents");
        assert_ne!(older, text);
        fs::write(&file, older).unwrap();
        assert!(!stage.setup().is_agreed);
        assert!(matches!(stage.refusal(), Error::NotAgreed));
    }

    #[test]
    fn settings_that_cannot_be_read_are_no_consent() {
        let stage = Stage::new();
        stage.suggester.keep_key(KEY).unwrap();
        stage.agree();
        let file = stage.suggester.folder.join(FILE);
        for text in [
            "",
            "{",
            r#"{"agreed": true}"#,
            r#"{"agreed": {}, "more": 1}"#,
        ] {
            fs::write(&file, text).unwrap();
            let error = stage.refusal();
            assert!(matches!(error, Error::Load { .. }), "{text}: {error}");
            // What cannot be read is not written over.
            stage.suggester.agree(stage.root.path(), true).unwrap_err();
            assert_eq!(fs::read_to_string(&file).unwrap(), text);
        }
    }

    #[test]
    fn a_project_that_wants_no_suggestions_gets_none() {
        let stage = Stage::new();
        stage.suggester.keep_key(KEY).unwrap();
        stage.agree();
        stage.write(
            "tsom.toml",
            "suggestions = false\n[work.memo]\nfiles = ['memo/*.md']\n",
        );
        assert!(matches!(stage.refusal(), Error::SuggestionsOff));
        let setup = stage.setup();
        assert!(setup.is_off && setup.stopped.unwrap().contains("suggestions = false"));
        // It says so with no document open too, and takes no new consent.
        let setup = stage.suggester.setup(stage.root.path(), None).unwrap();
        assert!(setup.is_off);
        let refused = stage.suggester.agree(stage.root.path(), true).unwrap_err();
        assert!(matches!(refused, Error::SuggestionsOff));
        // The writer can still take theirs back.
        stage.suggester.agree(stage.root.path(), false).unwrap();
        assert!(!stage.setup().is_agreed);
    }

    #[test]
    fn a_private_document_is_named_before_the_consent() {
        let stage = Stage::new();
        stage.suggester.keep_key(KEY).unwrap();
        for (private, expected) in [
            ("memo/\n", "keeps `memo/a.md` private"),
            ("memo/*.md\n", "line 1 is not a path"),
        ] {
            stage.write(".yidam/private-paths", private);
            let setup = stage.setup();
            assert!(!setup.is_off);
            assert!(setup.stopped.unwrap().contains(expected));
            assert!(stage.refusal().to_string().contains(expected));
        }
    }

    #[test]
    fn with_no_key_nothing_is_sent() {
        let stage = Stage::new();
        stage.agree();
        assert!(!stage.setup().has_key);
        let error = stage.refusal();
        assert!(matches!(error, Error::NoSuggestion(NoAnswer::NoKey)));
        let untested = stage.suggester.test_key().unwrap_err();
        assert!(matches!(untested, Error::Key(NoAnswer::NoKey)));
        stage.suggester.keep_key(KEY).unwrap();
        assert!(stage.setup().has_key);
        stage.suggester.take_key_away().unwrap();
        assert!(!stage.setup().has_key);
        assert!(matches!(
            stage.refusal(),
            Error::NoSuggestion(NoAnswer::NoKey)
        ));
    }

    #[test]
    fn the_key_is_in_no_file_and_no_answer() {
        let stage = Stage::new();
        // What is copied often brings a line end.
        stage.suggester.keep_key(&format!("  {KEY}\n")).unwrap();
        stage.agree();
        assert_eq!(stage.suggester.keys.read().unwrap(), KEY);
        let setup = serde_json::to_string(&stage.setup()).unwrap();
        assert!(!setup.contains(KEY), "{setup}");
        for folder in [stage.settings.path(), stage.root.path()] {
            for file in files(folder) {
                let text = fs::read_to_string(&file).unwrap();
                assert!(!text.contains(KEY), "{}", file.display());
            }
        }
        let bad = "sk-ant-made up";
        let error = stage.suggester.keep_key(bad).unwrap_err();
        assert!(matches!(error, Error::Key(NoAnswer::NotAKey)));
        assert!(!format!("{error} {error:?}").contains(bad));
        // The one before it stays.
        assert_eq!(stage.suggester.keys.read().unwrap(), KEY);
    }

    fn files(folder: &Path) -> Vec<PathBuf> {
        let paths = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path());
        paths
            .flat_map(|path| {
                if path.is_dir() {
                    files(&path)
                } else {
                    vec![path]
                }
            })
            .collect()
    }

    #[test]
    fn a_test_of_the_key_sends_nothing_of_the_project() {
        let stage = Stage::new();
        stage.suggester.keep_key(KEY).unwrap();
        stage.api.push_json(
            200,
            json!({
                "type": "model",
                "id": "claude-sonnet-5-6",
                "display_name": "Claude Sonnet 5.6",
                "created_at": "2026-12-01T00:00:00Z",
            })
            .to_string(),
        );
        // No consent was given, and none is needed.
        stage.suggester.test_key().unwrap();
        let sent = stage.api.last_request();
        assert_eq!(sent.method, "GET");
        assert!(
            sent.uri
                .to_string()
                .ends_with("/v1/models/claude-sonnet-5-6"),
            "{}",
            sent.uri
        );
        assert!(sent.body.is_empty());
    }

    #[test]
    fn a_key_that_the_provider_refuses_is_named_so() {
        let stage = Stage::new();
        stage.suggester.keep_key(KEY).unwrap();
        for _ in 0..3 {
            stage
                .api
                .push_api_error(401, ErrorType::Authentication, "invalid x-api-key");
        }
        let error = stage.suggester.test_key().unwrap_err();
        assert!(matches!(error, Error::Key(NoAnswer::KeyRefused)));
        let offline = Stage::new();
        offline.suggester.keep_key(KEY).unwrap();
        for _ in 0..3 {
            offline
                .api
                .push_error(TransportError::connect("no network"));
        }
        let error = offline.suggester.test_key().unwrap_err();
        assert!(matches!(error, Error::Key(NoAnswer::NotReached)));
    }

    #[test]
    fn a_store_that_does_not_answer_stops_the_setup() {
        let stage = Stage::new();
        stage.agree();
        let without = on(&stage.settings, KeyStore::that_is_missing(), &stage.api);
        for error in [
            without.setup(stage.root.path(), None).unwrap_err(),
            without
                .suggest(stage.root.path(), "memo/a.md", "It fell.")
                .unwrap_err(),
        ] {
            assert!(matches!(error, Error::KeyStore { .. }), "{error}");
        }
        assert!(stage.api.requests().is_empty());
    }

    #[test]
    fn the_notice_names_the_model_and_links_to_safe_pages() {
        let notice = notice();
        let says = words_of(&notice);
        for part in [
            "Anthropic",
            "Claude Sonnet 5.6",
            "10 nodes",
            "up to 3 of",
            "the whole text of each node",
        ] {
            assert!(says.contains(part), "{part}: {says}");
        }
        assert!(!notice.links.is_empty());
        for (at, link) in notice.links.iter().enumerate() {
            assert!(link.address.starts_with("https://"), "{}", link.address);
            assert_eq!(address_of(at).unwrap(), link.address);
        }
        let none = address_of(notice.links.len()).unwrap_err();
        assert!(matches!(none, Error::NoLink(_)), "{none}");
        let page: Value = serde_json::to_value(notice).unwrap();
        assert!(page["says"].is_array() && page["links"].is_array());
    }
}
