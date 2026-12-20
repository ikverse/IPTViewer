//! Logins, kept in Windows' credential store (Credential Manager › Windows credentials).
//! Never in a file or the log. Tests use `MemorySecrets`.
//!
//! Entries: "IPTViewer/provider/<id>" for each provider, and the first version's
//! "IPTViewer/provider", which is moved to the first provider once; "IPTViewer/account" for
//! the sync account (see `ACCOUNT_ENTRY`). Version 2's TMDB key
//! ("IPTViewer/tmdb") is deleted at start: posters need no key now.

use std::cell::RefCell;
use std::collections::HashMap;

/// The first version's single entry.
pub const OLD_ENTRY: &str = "IPTViewer/provider";
/// Version 2's TMDB key, deleted at start.
pub const OLD_TMDB_ENTRY: &str = "IPTViewer/tmdb";

/// The IPTViewer account (sync): its email as the user name and, as the secret part, the
/// account id and the long-lived sync pass Firebase gave at sign-in. Never the password.
pub const ACCOUNT_ENTRY: &str = "IPTViewer/account";

/// The saved account as a `Login`: server = account id, username = email,
/// password = the long-lived sync pass.
pub fn account_login(uid: &str, email: &str, refresh_token: &str) -> Login {
    Login { server: uid.to_string(), username: email.to_string(), password: refresh_token.to_string() }
}

/// A provider's entry.
pub fn provider_entry(id: &str) -> String {
    format!("IPTViewer/provider/{id}")
}

/// The saved login: provider address, username, password.
#[derive(Clone, PartialEq, Eq)]
pub struct Login {
    pub server: String,
    pub username: String,
    pub password: String,
}

impl std::fmt::Debug for Login {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Login").field("server", &"***").field("username", &"***").field("password", &"***").finish()
    }
}

pub trait Secrets {
    fn save(&self, entry: &str, login: &Login) -> Result<(), String>;
    fn load(&self, entry: &str) -> Option<Login>;
    /// Removing an entry that is not there is not an error.
    fn delete(&self, entry: &str) -> Result<(), String>;
}

/// In memory only (tests).
#[derive(Default)]
pub struct MemorySecrets(pub RefCell<HashMap<String, Login>>);

impl Secrets for MemorySecrets {
    fn save(&self, entry: &str, login: &Login) -> Result<(), String> {
        self.0.borrow_mut().insert(entry.to_string(), login.clone());
        Ok(())
    }
    fn load(&self, entry: &str) -> Option<Login> {
        self.0.borrow().get(entry).cloned()
    }
    fn delete(&self, entry: &str) -> Result<(), String> {
        self.0.borrow_mut().remove(entry);
        Ok(())
    }
}

/// Windows' credential store. The username is the credential's user name; the address and
/// password are its secret part ("address\npassword").
pub struct WindowsSecrets {
    /// put before every entry name (the test that checks the store uses its own)
    prefix: String,
}

impl WindowsSecrets {
    pub fn new() -> Self {
        WindowsSecrets { prefix: String::new() }
    }
    pub fn with_prefix(prefix: &str) -> Self {
        WindowsSecrets { prefix: prefix.into() }
    }
    fn target(&self, entry: &str) -> Vec<u16> {
        wide(&format!("{}{entry}", self.prefix))
    }
}

impl Default for WindowsSecrets {
    fn default() -> Self {
        Self::new()
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
impl Secrets for WindowsSecrets {
    fn save(&self, entry: &str, login: &Login) -> Result<(), String> {
        use windows_sys::Win32::Security::Credentials::{CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC};
        let mut target = self.target(entry);
        let mut user = wide(&login.username);
        let mut blob: Vec<u8> = format!("{}\n{}", login.server, login.password).into_bytes();
        let cred = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: user.as_mut_ptr(),
            ..Default::default()
        };
        // SAFETY: every pointer refers to a live, NUL-terminated (strings) buffer of the given size.
        let ok = unsafe { CredWriteW(&cred, 0) };
        blob.iter_mut().for_each(|b| *b = 0);
        if ok == 0 { Err(format!("The login could not be saved in Windows' credential store (error {}).", last_error())) } else { Ok(()) }
    }

    fn load(&self, entry: &str) -> Option<Login> {
        use windows_sys::Win32::Security::Credentials::{CredFree, CredReadW, CREDENTIALW, CRED_TYPE_GENERIC};
        let target = self.target(entry);
        let mut p: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: target is NUL-terminated; on success p points to a block CredFree releases.
        let ok = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut p) };
        if ok == 0 || p.is_null() {
            return None;
        }
        // SAFETY: p is valid until CredFree; the blob has CredentialBlobSize bytes.
        let out = unsafe {
            let c = &*p;
            let mut bytes = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec();
            let user = if c.UserName.is_null() {
                String::new()
            } else {
                let mut n = 0;
                while *c.UserName.add(n) != 0 {
                    n += 1;
                }
                String::from_utf16_lossy(std::slice::from_raw_parts(c.UserName, n))
            };
            let text = String::from_utf8(bytes.clone()).ok();
            bytes.iter_mut().for_each(|b| *b = 0);
            CredFree(p as *const _);
            text.and_then(|t| t.split_once('\n').map(|(s, pw)| Login { server: s.to_string(), username: user, password: pw.to_string() }))
        };
        out
    }

    fn delete(&self, entry: &str) -> Result<(), String> {
        use windows_sys::Win32::Foundation::ERROR_NOT_FOUND;
        use windows_sys::Win32::Security::Credentials::{CredDeleteW, CRED_TYPE_GENERIC};
        let target = self.target(entry);
        // SAFETY: target is NUL-terminated.
        let ok = unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
        if ok == 0 && last_error() != ERROR_NOT_FOUND {
            return Err(format!("The saved login could not be removed (error {}).", last_error()));
        }
        Ok(())
    }
}

#[cfg(windows)]
fn last_error() -> u32 {
    // SAFETY: plain thread-local read.
    unsafe { windows_sys::Win32::Foundation::GetLastError() }
}
