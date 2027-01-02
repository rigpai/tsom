//! Keeps the writer's key in the system's own store, and nowhere else (RFC-0001, "How the key and the consent work").
//!
//! An error of the store's library can hold the secret that it failed on. So no such error leaves this module. It gives
//! the reason in words of its own.

use std::collections::HashMap;
use std::sync::Arc;

use keyring_core::{CredentialStore, Entry, Error as StoreError, Result as StoreResult};

use crate::{Error, NoAnswer};

const SERVICE: &str = "ai.rigp.tsom";
const ACCOUNT: &str = "anthropic-api-key";

/// What the writer calls the store.
pub(crate) const PLACE: &str = if cfg!(target_os = "macos") {
    "the macOS Keychain"
} else {
    "the system's Secret Service"
};

/// The name that the store's search gives an account. The store of Linux alone calls it a user's name.
const ACCOUNT_NAME: &str = if cfg!(all(target_os = "linux", not(test))) {
    "username"
} else {
    "user"
};

type Open = dyn Fn() -> StoreResult<Arc<CredentialStore>> + Send + Sync;

/// The one place of the key. It opens the store for each call, because the writer may start or unlock it in between.
pub(crate) struct KeyStore(Box<Open>);

impl KeyStore {
    pub fn of_the_system() -> Self {
        Self(Box::new(system))
    }

    #[cfg(test)]
    pub fn of(store: Arc<CredentialStore>) -> Self {
        Self(Box::new(move || Ok(store.clone())))
    }

    #[cfg(test)]
    pub fn that_is_missing() -> Self {
        Self(Box::new(|| {
            Err(StoreError::NoStorageAccess("nobody answers".into()))
        }))
    }

    /// Whether there is a key. It looks for the entry and does not read the key, so the Keychain has nothing to ask.
    pub fn holds_one(&self) -> Result<bool, Error> {
        let spec = HashMap::from([("service", SERVICE), (ACCOUNT_NAME, ACCOUNT)]);
        let found = (self.0)().and_then(|store| store.search(&spec));
        Ok(!found.map_err(refusal)?.is_empty())
    }

    pub fn read(&self) -> Result<String, Error> {
        match self.entry().and_then(|entry| entry.get_password()) {
            Err(StoreError::NoEntry) => Err(NoAnswer::NoKey.into()),
            Err(StoreError::BadEncoding(_)) => Err(NoAnswer::NotAKey.into()),
            key => key.map_err(refusal),
        }
    }

    /// Keeps `key` in place of the one before it.
    pub fn keep(&self, key: &str) -> Result<(), Error> {
        self.entry()
            .and_then(|entry| entry.set_password(key))
            .map_err(refusal)
    }

    pub fn take_away(&self) -> Result<(), Error> {
        match self.entry().and_then(|entry| entry.delete_credential()) {
            Err(StoreError::NoEntry) => Ok(()),
            done => done.map_err(refusal),
        }
    }

    fn entry(&self) -> StoreResult<Entry> {
        (self.0)()?.build(SERVICE, ACCOUNT, None)
    }
}

#[cfg(target_os = "macos")]
fn system() -> StoreResult<Arc<CredentialStore>> {
    Ok(apple_native_keyring_store::keychain::Store::new()?)
}

#[cfg(target_os = "linux")]
fn system() -> StoreResult<Arc<CredentialStore>> {
    Ok(zbus_secret_service_keyring_store::Store::new()?)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn system() -> StoreResult<Arc<CredentialStore>> {
    Err(StoreError::NoDefaultStore)
}

fn refusal(error: StoreError) -> Error {
    let reason = match error {
        // These two hold what the system said, and not what the store holds.
        StoreError::PlatformFailure(said) | StoreError::NoStorageAccess(said) => said.to_string(),
        StoreError::NoEntry => "the key is gone".to_owned(),
        StoreError::Ambiguous(_) => {
            format!("it holds more than one entry for `{SERVICE}`. Remove them, then give the key")
        }
        StoreError::BadEncoding(_) | StoreError::BadDataFormat(..) => {
            "what it holds is not a key".to_owned()
        }
        StoreError::NoDefaultStore => "tsom knows no such store on this system".to_owned(),
        _ => "it refused, and tsom does not know why".to_owned(),
    };
    Error::KeyStore {
        place: PLACE,
        reason,
    }
}

#[cfg(test)]
mod tests {
    use keyring_core::mock;

    use super::*;

    const KEY: &str = "sk-ant-made-up";

    fn store() -> (KeyStore, Arc<CredentialStore>) {
        let store: Arc<CredentialStore> = mock::Store::new().unwrap();
        (KeyStore::of(store.clone()), store)
    }

    /// Makes the next call of the store end with `error`.
    fn fail(store: &Arc<CredentialStore>, error: StoreError) {
        let entry = store.build(SERVICE, ACCOUNT, None).unwrap();
        let cred: &mock::Cred = entry.as_any().downcast_ref().unwrap();
        cred.set_error(error);
    }

    #[test]
    fn a_key_is_kept_changed_and_taken_away() {
        let (keys, _) = store();
        assert!(!keys.holds_one().unwrap());
        keys.take_away().unwrap();
        keys.keep("sk-ant-first").unwrap();
        keys.keep(KEY).unwrap();
        assert!(keys.holds_one().unwrap());
        assert_eq!(keys.read().unwrap(), KEY);
        keys.take_away().unwrap();
        assert!(!keys.holds_one().unwrap());
        let gone = keys.read().unwrap_err();
        assert!(
            matches!(gone, Error::NoSuggestion(NoAnswer::NoKey)),
            "{gone}"
        );
    }

    #[test]
    fn no_error_of_the_store_gives_the_key_away() {
        let (keys, store) = store();
        keys.keep(KEY).unwrap();
        let bytes = || KEY.as_bytes().to_vec();
        for error in [
            || StoreError::BadEncoding(KEY.as_bytes().to_vec()),
            || StoreError::BadDataFormat(KEY.as_bytes().to_vec(), KEY.into()),
            || StoreError::BadStoreFormat(KEY.to_owned()),
            || StoreError::Invalid("password".to_owned(), KEY.to_owned()),
            || StoreError::NotSupportedByStore(KEY.to_owned()),
        ] {
            fail(&store, error());
            let read = keys.read().unwrap_err();
            fail(&store, error());
            let kept = keys.keep(KEY).unwrap_err();
            fail(&store, error());
            let taken = keys.take_away().unwrap_err();
            for error in [read, kept, taken] {
                let said = format!("{error} {error:?}");
                assert!(!said.contains(KEY), "{said}");
                assert!(!said.contains(&format!("{:?}", bytes())), "{said}");
            }
        }
        assert_eq!(keys.read().unwrap(), KEY);
    }

    #[test]
    fn a_store_that_does_not_answer_is_named() {
        let keys = KeyStore::that_is_missing();
        for error in [
            keys.holds_one().unwrap_err(),
            keys.read().unwrap_err(),
            keys.keep(KEY).unwrap_err(),
            keys.take_away().unwrap_err(),
        ] {
            let said = error.to_string();
            assert!(
                said.contains(PLACE) && said.contains("nobody answers"),
                "{said}"
            );
        }
    }
}
