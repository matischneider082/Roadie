//! macOS asks the player itself when somebody wants to connect, and Linux desktops hardly ever have a firewall
//! that keeps a home network out. Neither can be asked without being an administrator.

/// Nobody can say.
pub fn lets_through(_port: u16) -> Option<bool> {
    None
}
