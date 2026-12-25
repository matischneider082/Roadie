//! Windows Credential Manager.

use super::Key;
use windows::{
    core::{Error, HRESULT, HSTRING, PWSTR},
    Win32::{
        Foundation::ERROR_NOT_FOUND,
        Security::Credentials::{
            CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
            CRED_TYPE_GENERIC,
        },
    },
};
use zeroize::{Zeroize, Zeroizing};

fn entry(group: &str, service: &str) -> HSTRING {
    HSTRING::from(format!("{group}/{service}"))
}

pub fn write(group: &str, service: &str, key: &Key) -> Result<(), String> {
    let mut name = entry(group, service).to_vec();
    name.push(0);
    let mut user: Vec<u16> = "Roadie\0".encode_utf16().collect();
    let mut secret = Zeroizing::new(key.reveal().as_bytes().to_vec());
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(name.as_mut_ptr()),
        CredentialBlobSize: secret.len() as u32,
        CredentialBlob: secret.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: PWSTR(user.as_mut_ptr()),
        ..Default::default()
    };
    // SAFETY: every pointer is to a buffer above that outlives the call; the texts end in zero.
    unsafe { CredWriteW(&credential, 0) }
        .map_err(|e| format!("Windows could not keep the key: {}.", plain(&e)))
}

pub fn read(group: &str, service: &str) -> Option<Key> {
    let mut found: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: on success Windows points `found` at a credential that is ours until `CredFree`. The key
    // is copied out and erased before that.
    unsafe {
        CredReadW(&entry(group, service), CRED_TYPE_GENERIC, None, &mut found).ok()?;
        let credential = &*found;
        let key = (!credential.CredentialBlob.is_null()).then(|| {
            let secret = std::slice::from_raw_parts_mut(
                credential.CredentialBlob,
                credential.CredentialBlobSize as usize,
            );
            let key = std::str::from_utf8(secret).map(|s| Zeroizing::new(s.to_owned()));
            secret.zeroize();
            key.ok()
        });
        CredFree(found.cast());
        key.flatten().filter(|k| !k.is_empty()).map(Key)
    }
}

/// Fine when there is none.
pub fn delete(group: &str, service: &str) -> Result<(), String> {
    // SAFETY: a plain call with a text that outlives it.
    match unsafe { CredDeleteW(&entry(group, service), CRED_TYPE_GENERIC, None) } {
        Err(e) if e.code() != HRESULT::from(ERROR_NOT_FOUND) => {
            Err(format!("Windows could not delete the key: {}.", plain(&e)))
        }
        _ => Ok(()),
    }
}

/// Windows' own words, without the full stop.
fn plain(e: &Error) -> String {
    let words = e.message();
    let words = words.trim().trim_end_matches('.');
    if words.is_empty() {
        format!("error {:#x}", e.code().0)
    } else {
        words.to_owned()
    }
}
