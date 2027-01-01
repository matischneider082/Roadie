//! What the panel says, and what to offer when something went wrong. The web app says the same.

use crate::host::signin::SubscriptionProvider;
use rh_ai::provider::{Problem, ProblemKind, Provider, ProviderInfo};
use std::time::Duration;

/// One tap sends these.
pub const STARTERS: [&str; 5] = [
    "Darker",
    "More space",
    "Like an old record",
    "Softer attack",
    "Surprise me",
];

/// For the first time, when nobody knows yet what can be said.
pub const EXAMPLES: [&str; 3] = [
    "A warm electric piano in a small club at night",
    "Deep, round bass that slides between notes",
    "Strings that swell slowly behind me",
];

/// The service as the start of a sentence.
pub fn name_of(info: &ProviderInfo) -> &'static str {
    match info.id {
        Provider::Custom => "The service",
        _ => info.name,
    }
}

/// Who answers now, and what it gets of the player's.
pub fn who_answers(
    info: &ProviderInfo,
    subscription: Option<SubscriptionProvider>,
) -> (&'static str, String) {
    const GETS: &str =
        "It gets your wish and the settings of this sound. Your songs and your playing stay here.";
    if let Some(account) = subscription {
        return (account.name(), format!("Through your subscription. {GETS}"));
    }
    if info.local {
        let stays = "It runs on this computer, and nothing leaves it.";
        return (info.name, stays.into());
    }
    let name = match info.id {
        Provider::Custom => "Your own service",
        _ => info.name,
    };
    (name, GETS.into())
}

/// What is going on, in one line.
pub fn progress(info: &ProviderInfo, busy: bool) -> String {
    going_on(name_of(info), busy)
}

/// The same for whoever is called this.
pub fn going_on(name: &str, busy: bool) -> String {
    if busy {
        format!("{name} is busy. Asking again in a moment")
    } else {
        format!("{name} is working on it")
    }
}

/// Seconds are only of interest once it takes a while.
pub fn waited_for(time: Duration) -> String {
    match time.as_secs() {
        0..=4 => String::new(),
        s @ 5..=59 => format!("{s} s"),
        s => format!("{} min {} s", s / 60, s % 60),
    }
}

/// What the button under a problem does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remedy {
    /// Send the wish once more.
    Again,
    /// Ask for a single sound.
    One,
    /// Put the wish back into the field.
    Reword,
    Service,
    Models,
    /// Open `problem.link`.
    Link,
}

/// The one button that helps.
pub fn help_for(problem: &Problem, ideas: u8) -> (&'static str, Remedy) {
    use ProblemKind::*;
    match problem.kind {
        NoKey => ("Add a key", Remedy::Service),
        BadKey => ("Change the key", Remedy::Service),
        NoCredit if !problem.link.is_empty() => ("Add credit", Remedy::Link),
        LimitReached if !problem.link.is_empty() => ("See the limits", Remedy::Link),
        BadModel | BadFormat => ("Choose a model", Remedy::Models),
        Refused => ("Change the words", Remedy::Reword),
        CutOff if ideas > 1 => ("Ask for one sound", Remedy::One),
        _ => ("Try again", Remedy::Again),
    }
}

/// What a service costs, in one line. Its own page says more.
pub fn what_it_takes(info: &ProviderInfo) -> &'static str {
    match info.id {
        Provider::Gemini => "Free to start with",
        Provider::Claude => "Needs credit at Anthropic",
        Provider::OpenAi => "The makers of ChatGPT. Needs credit there",
        Provider::OpenRouter => "Models of many makers, some of them free",
        _ => info.note.trim_end_matches('.'),
    }
}

/// The same on its own page.
pub fn about_service(info: &ProviderInfo) -> &'static str {
    match info.id {
        // Whoever has a subscription is told how to use it, not that it is worth nothing here.
        Provider::Claude => {
            "By Anthropic. A key needs credit there, which is paid for apart from a subscription."
        }
        _ => info.note,
    }
}

/// Whom the wish goes to, and what of the player's goes with it.
pub fn what_is_sent(info: &ProviderInfo) -> String {
    let what = "Your wish and the settings of the sound you are playing";
    let whom = match info.id {
        Provider::Custom => "the address above",
        _ => info.name,
    };
    if info.local {
        format!("{what} go to {whom} on this computer. Nothing leaves it.")
    } else {
        format!("{what} go to {whom}. Your songs and your playing stay here.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rh_ai::provider::catalogue;

    fn problem(kind: ProblemKind, link: &str) -> Problem {
        Problem {
            kind,
            say: String::new(),
            link: link.into(),
            detail: String::new(),
            retry_after_secs: None,
        }
    }

    #[test]
    fn every_problem_has_one_button_that_helps() {
        let help = |kind, link| help_for(&problem(kind, link), 3);
        assert_eq!(help(ProblemKind::NoKey, "https://a").1, Remedy::Service);
        assert_eq!(help(ProblemKind::NoCredit, "https://a").1, Remedy::Link);
        assert_eq!(help(ProblemKind::NoCredit, "").1, Remedy::Again);
        assert_eq!(help(ProblemKind::BadModel, "").1, Remedy::Models);
        assert_eq!(help(ProblemKind::Refused, "").1, Remedy::Reword);
        assert_eq!(help(ProblemKind::CutOff, "").1, Remedy::One);
        let one = help_for(&problem(ProblemKind::CutOff, ""), 1);
        assert_eq!(one.1, Remedy::Again);
        assert_eq!(help(ProblemKind::Unreachable, "").1, Remedy::Again);
    }

    #[test]
    fn whoever_answers_says_what_it_gets() {
        for info in catalogue() {
            let (name, gets) = who_answers(info, None);
            assert!(!name.is_empty());
            assert_eq!(gets.contains("nothing leaves it"), info.local, "{gets}");
            assert_eq!(gets.contains("songs"), !info.local, "{gets}");
            // An account is asked instead, whatever else is set up.
            let (name, gets) = who_answers(info, Some(SubscriptionProvider::ChatGpt));
            assert_eq!(name, "ChatGPT");
            assert!(gets.starts_with("Through your subscription."), "{gets}");
        }
    }

    #[test]
    fn a_service_is_named_so_that_the_sentence_works() {
        for info in catalogue() {
            assert!(progress(info, false).ends_with("is working on it"));
            let sent = what_is_sent(info);
            assert_eq!(sent.contains("Nothing leaves it"), info.local, "{sent}");
        }
        assert_eq!(waited_for(Duration::from_secs(3)), "");
        assert_eq!(waited_for(Duration::from_secs(48)), "48 s");
        assert_eq!(waited_for(Duration::from_secs(75)), "1 min 15 s");
    }
}
