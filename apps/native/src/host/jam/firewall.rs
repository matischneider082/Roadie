//! Whether Windows' firewall lets other devices through to us. Only asks; nothing here changes a setting.
//!
//! When a program listens on the network for the first time, Windows asks the player whether to allow it.
//! Until they answer, and for good when they say no, others cannot connect and get no answer at all. So
//! the app looks for itself and says what to do.

use windows::{
    core::BSTR,
    Win32::{
        NetworkManagement::WindowsFirewall::{
            INetFwMgr, NetFwMgr, NET_FW_IP_PROTOCOL_TCP, NET_FW_IP_VERSION_V4,
        },
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
                COINIT_MULTITHREADED,
            },
            Variant::VARIANT,
        },
    },
};

/// `None` when Windows does not say. Takes a moment, so not on the interface's thread.
pub fn lets_through(port: u16) -> Option<bool> {
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: undoes the successful call below, on the same thread.
            unsafe { CoUninitialize() };
        }
    }
    // SAFETY: a plain call.
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }
        .ok()
        .ok()?;
    let _com = Com;
    ask(port).ok()
}

fn ask(port: u16) -> windows::core::Result<bool> {
    let program = std::env::current_exe().unwrap_or_default();
    let program = BSTR::from(program.to_string_lossy().as_ref());
    let (mut allowed, mut restricted) = (VARIANT::default(), VARIANT::default());
    // SAFETY: COM is ready on this thread, and the answers are written into two valid variants.
    unsafe {
        let firewall: INetFwMgr = CoCreateInstance(&NetFwMgr, None, CLSCTX_INPROC_SERVER)?;
        firewall.IsPortAllowed(
            &program,
            NET_FW_IP_VERSION_V4,
            port.into(),
            &BSTR::new(),
            NET_FW_IP_PROTOCOL_TCP,
            &mut allowed,
            &mut restricted,
        )?;
    }
    bool::try_from(&allowed)
}

#[cfg(test)]
mod tests {
    /// Changes nothing, but it asks the firewall of whoever runs the tests, so only on purpose:
    /// `cargo test -p roadie firewall -- --ignored`.
    #[test]
    #[ignore = "asks the firewall of this computer"]
    fn the_firewall_answers() {
        assert!(super::lets_through(7625).is_some());
    }
}
