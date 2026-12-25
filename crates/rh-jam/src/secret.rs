//! The part of an invitation link that must not be guessed, and tickets to come back with.

use std::{fmt, hint::black_box};

/// 128 random bits. In a link it is 32 letters and digits after the `#`.
#[derive(Clone)]
pub struct Secret([u8; 16]);

impl Secret {
    /// `random` must come from the operating system's random generator, fresh for every session.
    pub fn new(random: [u8; 16]) -> Self {
        Self(random)
    }

    /// What goes into the link.
    pub fn to_text(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Takes the same time whether the first letter is wrong or the last.
    pub(crate) fn is(&self, text: &str) -> bool {
        let right = self.to_text();
        let differences = right
            .bytes()
            .zip(text.bytes())
            .fold(0, |all, (a, b)| black_box(all | (a ^ b)));
        black_box(differences) == 0 && text.len() == right.len()
    }
}

/// Never shows the secret.
impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Secret(...)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_whole_secret_opens_the_door() {
        let secret = Secret::new([0xab; 16]);
        let text = secret.to_text();
        assert_eq!(text, "ab".repeat(16));
        assert!(secret.is(&text));
        for wrong in [
            "",
            "ab",
            &text[..31],
            &format!("{text}a"),
            &text.replacen('a', "b", 1),
        ] {
            assert!(!secret.is(wrong), "{wrong}");
        }
        assert!(!secret.is(&text.to_uppercase()));
    }

    #[test]
    fn printing_it_shows_nothing() {
        let secret = Secret::new([0xab; 16]);
        assert_eq!(format!("{secret:?}"), "Secret(...)");
        assert!(!format!("{:?}", crate::Hidden(secret.to_text())).contains("ab"));
    }
}
