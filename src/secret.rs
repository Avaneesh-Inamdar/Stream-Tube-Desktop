//! Keeps the sign-in in the OS credential store:
//! the Secret Service on Linux, Credential Manager on Windows and the Keychain on macOS.
//! Only a system without one keeps it in the database.

use keyring_core::{Entry, Error};
use std::sync::atomic::{AtomicBool, Ordering};

static HAS_STORE: AtomicBool = AtomicBool::new(false);

/// Keys that couldn't be read; saving them could overwrite the real sign-in.
static UNREADABLE: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Credential Manager on Windows holds at most 2,560 bytes per entry, stored as UTF-16,
/// so there longer values are split over `key`, `key 1`, `key 2`, …
const PIECE: usize = if cfg!(windows) { 600 } else { usize::MAX };

/// Connects to the credential store. Call once at startup, before anything is loaded.
pub fn init() {
    #[cfg(target_os = "linux")]
    let store = zbus_secret_service_keyring_store::Store::new();
    #[cfg(target_os = "windows")]
    let store = windows_native_keyring_store::Store::new();
    #[cfg(target_os = "macos")]
    let store = apple_native_keyring_store::keychain::Store::new();
    match store {
        Ok(store) => {
            keyring_core::set_default_store(store);
            HAS_STORE.store(true, Ordering::Relaxed);
        }
        Err(e) => eprintln!("no credential store, the sign-in stays in the database: {e}"),
    }
}

/// One entry per data folder, so separate profiles keep separate sign-ins.
fn entry(key: &str, piece: usize) -> keyring_core::Result<Entry> {
    let name = match piece {
        0 => key.to_string(),
        n => format!("{key} {n}"),
    };
    Entry::new(
        "StreamTube",
        &format!("{name} {}", crate::store::data_dir().display()),
    )
}

/// Reads every piece of `key` and joins them.
fn read(key: &str) -> keyring_core::Result<String> {
    let mut value = entry(key, 0)?.get_password()?;
    for piece in 1.. {
        match entry(key, piece)?.get_password() {
            Ok(more) => value.push_str(&more),
            Err(Error::NoEntry) => break,
            Err(err) => return Err(err),
        }
    }
    Ok(value)
}

/// Writes `value` in pieces, then deletes any left over from a longer value.
fn write(key: &str, value: &str) -> keyring_core::Result<()> {
    let chars: Vec<char> = value.chars().collect();
    let pieces: Vec<String> = chars.chunks(PIECE).map(|c| c.iter().collect()).collect();
    for (n, piece) in pieces.iter().enumerate() {
        entry(key, n)?.set_password(piece)?;
    }
    delete(key, pieces.len())
}

/// Deletes piece `from` of `key` and every piece after it.
fn delete(key: &str, from: usize) -> keyring_core::Result<()> {
    for piece in from.. {
        match entry(key, piece)?.delete_credential() {
            Ok(()) => {}
            Err(Error::NoEntry) => break,
            Err(err) => return Err(err),
        }
    }
    Ok(())
}

/// Returns the value saved under `key`, first moving it out of the database
/// if an older version stored it there.
pub fn load(key: &str) -> Option<String> {
    let old = crate::store::kv_get(key).filter(|v| !v.is_empty());
    if !HAS_STORE.load(Ordering::Relaxed) {
        return old;
    }
    if let Some(old) = old {
        save(key, &old);
        return Some(old);
    }
    match read(key) {
        Ok(value) => Some(value),
        Err(Error::NoEntry) => None,
        Err(err) => {
            eprintln!("couldn't read {key} from the credential store: {err}");
            UNREADABLE.lock().unwrap().push(key.to_string());
            None
        }
    }
}

/// Saves `value` under `key`; an empty one deletes it.
pub fn save(key: &str, value: &str) {
    if !HAS_STORE.load(Ordering::Relaxed) {
        crate::store::kv_set(key, value);
        return;
    }
    if UNREADABLE.lock().unwrap().iter().any(|k| k == key) {
        eprintln!("not saving {key}: it couldn't be read, so this could overwrite it");
        return;
    }
    let saved = match value {
        "" => delete(key, 0),
        _ => write(key, value),
    };

    // a locked or failing store gets nothing new in plaintext: the new value lives only in
    // memory until StreamTube closes, and a copy an older version left in the database
    // stays until a save succeeds
    if let Err(err) = &saved {
        eprintln!("couldn't save {key} to the credential store: {err}");
    }
    if saved.is_ok() || value.is_empty() {
        crate::store::kv_set(key, "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyring_core::mock;
    use std::sync::{Mutex, MutexGuard};

    /// The keyring, `HAS_STORE` and the database are shared, so these tests take turns.
    static TURN: Mutex<()> = Mutex::new(());

    /// A fresh fake keyring; in tests `data_dir()` is already a temporary folder.
    fn fake_keyring(available: bool) -> MutexGuard<'static, ()> {
        let turn = TURN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        keyring_core::set_default_store(mock::Store::new().unwrap());
        HAS_STORE.store(available, Ordering::Relaxed);
        UNREADABLE.lock().unwrap().clear();
        turn
    }

    /// Makes the next keyring call for `key` fail, the way a locked wallet does.
    fn lock_wallet(key: &str) {
        let item = entry(key, 0).unwrap();
        let fake: &mock::Cred = item.as_any().downcast_ref().unwrap();
        fake.set_error(Error::NoStorageAccess("locked".into()));
    }

    fn in_keyring(key: &str) -> Option<String> {
        read(key).ok()
    }

    fn in_database(key: &str) -> Option<String> {
        crate::store::kv_get(key).filter(|v| !v.is_empty())
    }

    #[test]
    fn an_old_database_copy_moves_into_the_keyring() {
        let _turn = fake_keyring(true);
        crate::store::kv_set("test_migrate", "token");
        assert_eq!(load("test_migrate").as_deref(), Some("token"));
        assert_eq!(in_keyring("test_migrate").as_deref(), Some("token"));
        assert_eq!(in_database("test_migrate"), None);
    }

    #[test]
    fn without_a_keyring_the_database_keeps_it() {
        let _turn = fake_keyring(false);
        save("test_no_keyring", "token");
        assert_eq!(in_database("test_no_keyring").as_deref(), Some("token"));
        assert_eq!(load("test_no_keyring").as_deref(), Some("token"));
        assert_eq!(in_keyring("test_no_keyring"), None);
    }

    #[test]
    fn a_locked_wallet_gets_nothing_new_in_plaintext() {
        let _turn = fake_keyring(true);
        lock_wallet("test_locked_save");
        save("test_locked_save", "token");
        assert_eq!(in_database("test_locked_save"), None);
        assert_eq!(in_keyring("test_locked_save"), None);
    }

    #[test]
    fn a_locked_wallet_keeps_the_old_database_copy_until_a_save_works() {
        let _turn = fake_keyring(true);
        crate::store::kv_set("test_locked_migrate", "old token");
        lock_wallet("test_locked_migrate");
        assert_eq!(load("test_locked_migrate").as_deref(), Some("old token"));
        assert_eq!(
            in_database("test_locked_migrate").as_deref(),
            Some("old token")
        );
        save("test_locked_migrate", "new token");
        assert_eq!(
            in_keyring("test_locked_migrate").as_deref(),
            Some("new token")
        );
        assert_eq!(in_database("test_locked_migrate"), None);
    }

    #[test]
    fn a_list_that_couldnt_be_read_is_never_overwritten() {
        let _turn = fake_keyring(true);
        save("test_unreadable", "[account B, account C]");
        lock_wallet("test_unreadable");
        assert_eq!(load("test_unreadable"), None);
        save("test_unreadable", "[]");
        save("test_unreadable", "");
        assert_eq!(
            in_keyring("test_unreadable").as_deref(),
            Some("[account B, account C]")
        );
    }

    #[test]
    fn signing_out_deletes_it_everywhere() {
        let _turn = fake_keyring(true);
        save("test_sign_out", "token");
        crate::store::kv_set("test_sign_out", "old token");
        save("test_sign_out", "");
        assert_eq!(in_keyring("test_sign_out"), None);
        assert_eq!(in_database("test_sign_out"), None);
    }

    #[test]
    fn signing_out_with_a_locked_wallet_still_wipes_the_database() {
        let _turn = fake_keyring(true);
        crate::store::kv_set("test_locked_sign_out", "old token");
        lock_wallet("test_locked_sign_out");
        save("test_locked_sign_out", "");
        assert_eq!(in_database("test_locked_sign_out"), None);
    }

    #[test]
    #[cfg(windows)]
    fn a_long_value_is_split_and_joined_back() {
        let _turn = fake_keyring(true);
        let long = "é".repeat(PIECE * 2 + 1);
        save("test_long", &long);
        assert_eq!(entry("test_long", 2).unwrap().get_password().unwrap(), "é");
        assert_eq!(load("test_long"), Some(long));
        save("test_long", "short");
        assert_eq!(load("test_long").as_deref(), Some("short"));
        assert!(matches!(
            entry("test_long", 1).unwrap().get_password(),
            Err(Error::NoEntry)
        ));
        save("test_long", "");
        assert_eq!(in_keyring("test_long"), None);
    }
}
