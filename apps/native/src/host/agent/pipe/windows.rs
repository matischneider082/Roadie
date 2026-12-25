//! A named pipe that only this Windows user can open.

use super::MOST;
use std::{ffi::c_void, io, mem::size_of, os::windows::io::AsRawHandle, ptr, time::Duration};
use tokio::{
    net::windows::named_pipe::{ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions},
    time,
};
use windows::{
    core::{Owned, HSTRING, PWSTR},
    Win32::{
        Foundation::{HANDLE, HLOCAL},
        Security::{
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
                GetSecurityInfo, SDDL_REVISION_1, SE_KERNEL_OBJECT,
            },
            EqualSid, GetTokenInformation, TokenUser, OWNER_SECURITY_INFORMATION,
            PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    },
};

pub type Visitor = NamedPipeServer;
pub type Line = NamedPipeClient;

/// The pipe's name: one per Windows user. `group` is "roadie" except in tests.
pub fn name(group: &str) -> io::Result<String> {
    Ok(format!(r"\\.\pipe\{group}.v1.{}", Me::ask()?.as_text()?))
}

/// The Windows user this program runs as.
struct Me {
    /// Holds a `TOKEN_USER` and the identifier it points to. Of `u64`s, to be aligned for it.
    buffer: Vec<u64>,
}

impl Me {
    fn ask() -> io::Result<Self> {
        // SAFETY: the token is closed by `Owned`. The first call only asks for the size, and the second one
        // gets a buffer of at least that size.
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
            let token = Owned::new(token);
            let mut size = 0;
            let _ = GetTokenInformation(*token, TokenUser, None, 0, &mut size);
            let mut buffer = vec![0u64; (size as usize).max(size_of::<TOKEN_USER>()).div_ceil(8)];
            let room = (buffer.len() * 8) as u32;
            let to = buffer.as_mut_ptr().cast::<c_void>();
            GetTokenInformation(*token, TokenUser, Some(to), room, &mut size)?;
            Ok(Self { buffer })
        }
    }

    fn sid(&self) -> PSID {
        // SAFETY: `ask` has had Windows fill the buffer with a `TOKEN_USER`, and it is aligned.
        unsafe { (*self.buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid }
    }

    /// Like `S-1-5-21-...`.
    fn as_text(&self) -> io::Result<String> {
        let mut text = PWSTR::null();
        // SAFETY: on success `text` is a string that ends in zero and is ours to free.
        unsafe {
            ConvertSidToStringSidW(self.sid(), &mut text)?;
            let _free = Owned::new(HLOCAL(text.0.cast()));
            text.to_string().map_err(io::Error::other)
        }
    }
}

/// Waits for AI apps.
pub struct Door {
    name: String,
    waiting: NamedPipeServer,
}

impl Door {
    /// Fails when some other program has already taken the name.
    pub fn open(name: &str) -> io::Result<Self> {
        Ok(Self {
            name: name.into(),
            waiting: listen(name, true)?,
        })
    }

    pub async fn next(&mut self) -> io::Result<Visitor> {
        self.waiting.connect().await?;
        // The next one has to be there before this one is served, or a visitor would find no pipe at all.
        let next = loop {
            match listen(&self.name, false) {
                Ok(next) => break next,
                // All places are taken.
                Err(_) => time::sleep(Duration::from_millis(200)).await,
            }
        };
        Ok(std::mem::replace(&mut self.waiting, next))
    }
}

/// Wait for one more connection. `first` must be true for the first one, and fails when some other program
/// has already taken the name.
fn listen(name: &str, first: bool) -> io::Result<NamedPipeServer> {
    // Full access for this user, protected from inherited rules, and nobody else is mentioned. The owner is named
    // as well: what a program makes that runs as administrator would otherwise belong to all administrators, and
    // [`connect`] would not know it for our own.
    let me = Me::ask()?.as_text()?;
    let rules = HSTRING::from(format!("O:{me}D:P(A;;GA;;;{me})"));
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: Windows allocates the descriptor, which stays alive until after the pipe has been created. The
    // attributes are a plain structure of the right size that points to it.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            &rules,
            SDDL_REVISION_1,
            &mut descriptor,
            None,
        )?;
        let _free = Owned::new(HLOCAL(descriptor.0));
        let mut attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: false.into(),
        };
        ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .max_instances(MOST)
            .create_with_security_attributes_raw(name, ptr::from_mut(&mut attributes).cast())
    }
}

/// Connect to the running app. Fails when it is not there, or when the pipe belongs to someone else.
pub fn connect(name: &str) -> io::Result<NamedPipeClient> {
    let pipe = ClientOptions::new().open(name)?;
    if is_mine(HANDLE(pipe.as_raw_handle()))? {
        Ok(pipe)
    } else {
        Err(io::ErrorKind::PermissionDenied.into())
    }
}

/// Whether a pipe was made by the user this program runs as, and not by someone who took the name.
fn is_mine(pipe: HANDLE) -> io::Result<bool> {
    let me = Me::ask()?;
    let mut owner = PSID::default();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: `owner` points into the descriptor, which is freed after both have been compared.
    unsafe {
        GetSecurityInfo(
            pipe,
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            None,
            None,
            Some(&mut descriptor),
        )
        .ok()?;
        let _free = Owned::new(HLOCAL(descriptor.0));
        Ok(EqualSid(owner, me.sid()).is_ok())
    }
}

/// Who may do what with a pipe, in Windows' own notation.
#[cfg(test)]
fn rules_of(pipe: &NamedPipeClient) -> io::Result<String> {
    use windows::Win32::Security::{
        Authorization::ConvertSecurityDescriptorToStringSecurityDescriptorW,
        DACL_SECURITY_INFORMATION,
    };
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    let mut text = PWSTR::null();
    // SAFETY: both results are ours to free, and the text ends in zero.
    unsafe {
        GetSecurityInfo(
            HANDLE(pipe.as_raw_handle()),
            SE_KERNEL_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            None,
            None,
            Some(&mut descriptor),
        )
        .ok()?;
        let _free = Owned::new(HLOCAL(descriptor.0));
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut text,
            None,
        )?;
        let _free = Owned::new(HLOCAL(text.0.cast()));
        text.to_string().map_err(io::Error::other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_else_can_take_or_open_the_pipe() {
        let name = name(&format!("roadie-test-lock-{}", std::process::id())).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        runtime.unwrap().block_on(async {
            let _door = Door::open(&name).unwrap();
            assert!(Door::open(&name).is_err(), "the name is taken");
            let visitor = connect(&name).unwrap();
            let rules = rules_of(&visitor).unwrap();
            let me = name.rsplit(".v1.").next().unwrap();
            // Windows writes the administrator account that every computer has as two letters.
            let built_in = me.starts_with("S-1-5-21-") && me.ends_with("-500");
            let me = if built_in { "LA" } else { me };
            assert_eq!(
                rules,
                format!("D:P(A;;FA;;;{me})"),
                "one entry, for this user"
            );
        });
    }
}
