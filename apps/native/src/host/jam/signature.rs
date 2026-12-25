//! Who made a program, according to its Authenticode signature.

use std::{ffi::c_void, os::windows::ffi::OsStrExt, path::Path};
use windows::{
    core::{PCSTR, PCWSTR},
    Win32::{
        Foundation::{HANDLE, HWND},
        Security::{
            Cryptography::{
                szOID_ORGANIZATION_NAME, CertGetNameStringW, CERT_CONTEXT, CERT_NAME_ATTR_TYPE,
            },
            WinTrust::{
                WTHelperGetProvCertFromChain, WTHelperGetProvSignerFromChain,
                WTHelperProvDataFromStateData, WinVerifyTrust, WINTRUST_ACTION_GENERIC_VERIFY_V2,
                WINTRUST_DATA, WINTRUST_DATA_0, WINTRUST_FILE_INFO, WTD_CACHE_ONLY_URL_RETRIEVAL,
                WTD_CHOICE_FILE, WTD_DISABLE_MD2_MD4, WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT,
                WTD_REVOCATION_CHECK_NONE, WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE,
                WTD_STATEACTION_VERIFY, WTD_UI_NONE,
            },
        },
    },
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Unchanged since this organisation signed it, and Windows trusts the certificate.
    SignedBy(String),
    /// Not signed, changed afterwards, or signed by somebody Windows does not trust.
    NotTrusted,
}

/// How thoroughly to look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Care {
    /// The file and its certificate, without using the network.
    File,
    /// Ask the certificate's issuer as well whether it has been withdrawn.
    FileAndIssuer,
}

/// Ask Windows about a program file. Takes a moment, so not on the interface's thread.
pub fn check(program: &Path, care: Care) -> Verdict {
    let path: Vec<u16> = program.as_os_str().encode_wide().chain([0]).collect();
    let mut file = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: PCWSTR(path.as_ptr()),
        ..Default::default()
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut file },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_DISABLE_MD2_MD4
            | match care {
                Care::File => WTD_REVOCATION_CHECK_NONE | WTD_CACHE_ONLY_URL_RETRIEVAL,
                Care::FileAndIssuer => WTD_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT,
            },
        ..Default::default()
    };
    // SAFETY: `data` and what it points to outlive both calls, and the second one frees what the first one
    // has left in `hWVTStateData`. The signer is read in between, while that is still there.
    unsafe {
        let trusted = verify(&mut data) == 0;
        let name = trusted.then(|| signer(data.hWVTStateData)).flatten();
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        verify(&mut data);
        name.map_or(Verdict::NotTrusted, Verdict::SignedBy)
    }
}

/// # Safety
/// `data` must be complete, and what it points to must still be there.
unsafe fn verify(data: &mut WINTRUST_DATA) -> i32 {
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // No window: Windows is to ask nobody.
    let nobody = HWND(-1isize as *mut c_void);
    WinVerifyTrust(nobody, &mut action, (data as *mut WINTRUST_DATA).cast())
}

/// The organisation in the certificate that Windows has just verified the file with.
///
/// # Safety
/// `state` must come from a verification that has not been closed yet.
unsafe fn signer(state: HANDLE) -> Option<String> {
    let provider = WTHelperProvDataFromStateData(state);
    if provider.is_null() {
        return None;
    }
    let signer = WTHelperGetProvSignerFromChain(provider, 0, false, 0);
    if signer.is_null() {
        return None;
    }
    let certificate = WTHelperGetProvCertFromChain(signer, 0).as_ref()?;
    organisation(certificate.pCert)
}

/// # Safety
/// `certificate` must be null or point to a certificate.
unsafe fn organisation(certificate: *const CERT_CONTEXT) -> Option<String> {
    if certificate.is_null() {
        return None;
    }
    let mut name = [0u16; 256];
    let attribute: PCSTR = szOID_ORGANIZATION_NAME;
    let what = Some(attribute.0.cast::<c_void>());
    let len = CertGetNameStringW(certificate, CERT_NAME_ATTR_TYPE, 0, what, Some(&mut name));
    // The length includes the final zero; 1 means that there is no such name.
    let len = (len as usize).checked_sub(1).filter(|len| *len > 0)?;
    String::from_utf16(name.get(..len)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    /// A program on this computer that carries its signature inside, if there is one.
    fn signed_program() -> Option<PathBuf> {
        let places = [
            "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
            "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
            "C:/Program Files/nodejs/node.exe",
        ];
        places.map(PathBuf::from).into_iter().find(|p| p.is_file())
    }

    #[test]
    fn an_unsigned_program_is_not_trusted() {
        let ourselves = std::env::current_exe().unwrap();
        let nowhere = Path::new("C:/no/such/file.exe");
        assert_eq!(check(&ourselves, Care::File), Verdict::NotTrusted);
        assert_eq!(check(nowhere, Care::File), Verdict::NotTrusted);
    }

    #[test]
    fn a_signed_program_names_its_maker_until_it_is_changed() {
        let Some(program) = signed_program() else {
            eprintln!("skipped: there is no signed program to look at");
            return;
        };
        let Verdict::SignedBy(maker) = check(&program, Care::File) else {
            panic!("{} is signed", program.display());
        };
        assert!(!maker.is_empty());
        let copy = std::env::temp_dir().join(format!("roadie-signed-{}.exe", std::process::id()));
        let mut bytes = fs::read(&program).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 1;
        fs::write(&copy, bytes).unwrap();
        let verdict = check(&copy, Care::File);
        let _ = fs::remove_file(&copy);
        assert_eq!(verdict, Verdict::NotTrusted, "one changed bit is enough");
    }
}
