//! AI provider keys kept in the system's own store for secrets: the Keychain on macOS, the Credential Manager on Windows,
//! and the Secret Service (GNOME Keyring, KWallet) on Linux, so they are not lying in a file any program could read.
//! Where there is no such store (some Linux setups), [`get`] and [`set`] say so and the caller keeps the key in its
//! private settings file instead, as before.
//!
//! On macOS a store item belongs to the app that saved it, and an app without a Developer ID signature is a new app to the
//! Keychain after each update, so the first read after an update may ask the person to allow it.

/// The name every key is filed under, with one entry per provider.
#[cfg(not(test))]
const SERVICE: &str = "BrainBend Studio";

fn account(provider: &str) -> String { format!("ai-key-{provider}") }

/// The saved key for `provider`: `Ok(None)` when there is none, `Err` when the store cannot be used.
pub fn get(provider: &str) -> Result<Option<String>, String> { store::get(&account(provider)) }

/// Saves `key` for `provider`, or removes it when `key` is empty. `Err` when the store cannot be used.
pub fn set(provider: &str, key: &str) -> Result<(), String> { store::set(&account(provider), key.trim()) }

#[cfg(not(test))]
mod store {
    use keyring::{Entry, Error};

    fn entry(account: &str) -> Result<Entry, String> { Entry::new(super::SERVICE, account).map_err(|e| e.to_string()) }

    pub fn get(account: &str) -> Result<Option<String>, String> {
        match entry(account)?.get_password() {
            Ok(k) => Ok(Some(k).filter(|k| !k.trim().is_empty())),
            Err(Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn set(account: &str, key: &str) -> Result<(), String> {
        let e = entry(account)?;
        if key.is_empty() {
            return match e.delete_credential() { Ok(()) | Err(Error::NoEntry) => Ok(()), Err(e) => Err(e.to_string()) };
        }
        e.set_password(key).map_err(|e| e.to_string())
    }
}

/// Tests never touch the real store: each test thread has a store of its own, which a test can also make unavailable.
#[cfg(test)]
pub(crate) mod store {
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        static KEYS: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
        static AVAILABLE: RefCell<bool> = const { RefCell::new(true) };
    }

    /// Makes the store unavailable (`false`) or available again, for this test thread.
    pub fn set_available(on: bool) { AVAILABLE.with(|a| *a.borrow_mut() = on); }

    fn check() -> Result<(), String> { if AVAILABLE.with(|a| *a.borrow()) { Ok(()) } else { Err("no store here".into()) } }

    pub fn get(account: &str) -> Result<Option<String>, String> { check()?; Ok(KEYS.with(|k| k.borrow().get(account).cloned())) }

    pub fn set(account: &str, key: &str) -> Result<(), String> {
        check()?;
        KEYS.with(|k| { if key.is_empty() { k.borrow_mut().remove(account); } else { k.borrow_mut().insert(account.into(), key.into()); } });
        Ok(())
    }
}
