use super::*;
use crate::{provider::Provider, reply::write_sound};
use rh_model::Patch;
use serde_json::{json, Value};

fn ask() -> Ask {
    Ask {
        wish: "much darker".into(),
        current: rh_dsp::find_patch("velvet-room").unwrap().clone(),
        turns: Vec::new(),
        ideas: 1,
    }
}

fn job(provider: Provider) -> Job {
    let mut service = Service::of(provider);
    service.model = "some-model".into();
    Job::new(ask(), service, "a key")
}

fn sound(name: &str, tone: i32) -> Value {
    let mut sound = write_sound(&ask().current);
    sound["name"] = json!(name);
    sound["macros"]["tone"] = json!(tone);
    sound
}

fn chat(text: &str) -> Answer {
    let body =
        json!({"choices": [{"message": {"content": text}, "finish_reason": "stop"}]}).to_string();
    Answer::Http {
        status: 200,
        retry_after: None,
        body,
    }
}

fn good() -> Answer {
    chat(&json!({"say": "Darker now.", "sounds": [sound("Embers Low", 10)]}).to_string())
}

fn error(status: u16, message: &str, retry_after: Option<&str>) -> Answer {
    Answer::Http {
        status,
        retry_after: retry_after.map(str::to_owned),
        body: json!({"error": {"message": message}}).to_string(),
    }
}

fn body(step: &Step) -> Value {
    match step {
        Step::Http { request } => serde_json::from_str(request.body.as_ref().unwrap()).unwrap(),
        other => panic!("{other:?}"),
    }
}

fn done(step: Step) -> Vec<Patch> {
    match step {
        Step::Done { reply } => reply.sounds,
        other => panic!("{other:?}"),
    }
}

fn failed(step: Step) -> ProblemKind {
    match step {
        Step::Failed { problem } => problem.kind,
        other => panic!("{other:?}"),
    }
}

#[test]
fn one_question_one_answer() {
    let mut j = job(Provider::OpenAi);
    let first = body(&j.start());
    assert_eq!(first["messages"].as_array().unwrap().len(), 2);
    assert_eq!(done(j.answered(good()))[0].name, "Embers Low");
    assert_eq!(j.mode(), SchemaMode::Schema);
}

#[test]
fn asks_nobody_without_key_or_model() {
    let mut service = Service::of(Provider::Gemini);
    assert_eq!(
        failed(Job::new(ask(), service.clone(), " ").start()),
        ProblemKind::NoKey
    );
    service.model = " ".into();
    assert_eq!(
        failed(Job::new(ask(), service, "k").start()),
        ProblemKind::BadModel
    );
    assert_eq!(
        failed(Job::new(ask(), Service::of(Provider::Ollama), "").start()),
        ProblemKind::BadModel
    );
}

#[test]
fn waits_twice_and_no_longer() {
    let mut j = job(Provider::OpenAi);
    j.start();
    assert_eq!(
        j.answered(error(503, "busy", None)),
        Step::Wait { secs: 2.0 }
    );
    assert!(matches!(j.waited(), Step::Http { .. }));
    assert_eq!(
        j.answered(error(429, "slow", Some("7"))),
        Step::Wait { secs: 7.0 }
    );
    j.waited();
    assert_eq!(
        failed(j.answered(error(503, "busy", None))),
        ProblemKind::Busy
    );
    // Nobody sits through ten minutes.
    let mut j = job(Provider::OpenAi);
    j.start();
    assert_eq!(
        failed(j.answered(error(429, "slow", Some("600")))),
        ProblemKind::TooFast
    );
}

#[test]
fn does_not_insist_when_it_is_pointless() {
    for (answer, kind) in [
        (error(401, "no", None), ProblemKind::BadKey),
        (error(402, "no", None), ProblemKind::NoCredit),
        (Answer::Unreachable, ProblemKind::Unreachable),
        (Answer::TimedOut, ProblemKind::TimedOut),
    ] {
        let mut j = job(Provider::OpenAi);
        j.start();
        assert_eq!(failed(j.answered(answer)), kind);
    }
}

#[test]
fn falls_back_when_a_server_refuses_the_format() {
    let refusal = || error(400, "response_format is not supported", None);
    let mut j = job(Provider::Custom);
    assert_eq!(body(&j.start())["response_format"]["type"], "json_schema");
    assert_eq!(
        body(&j.answered(refusal()))["response_format"]["type"],
        "json_object"
    );
    assert!(body(&j.answered(refusal()))
        .get("response_format")
        .is_none());
    assert_eq!(done(j.answered(good())).len(), 1);
    assert_eq!(j.mode(), SchemaMode::Words);
    // Next time it starts there.
    let mut again = job(Provider::Custom).with_mode(j.mode());
    assert!(body(&again.start()).get("response_format").is_none());
    assert_eq!(failed(again.answered(refusal())), ProblemKind::BadFormat);
}

#[test]
fn drops_the_extras_first() {
    let mut j = job(Provider::OpenAi);
    assert_eq!(body(&j.start())["reasoning_effort"], "low");
    let second = body(&j.answered(error(400, "Unsupported parameter: reasoning_effort", None)));
    assert!(second.get("reasoning_effort").is_none());
    assert_eq!(second["response_format"]["type"], "json_schema");

    let mut j = Job::new(ask(), Service::of(Provider::Claude), "k");
    let Step::Claude { call } = j.start() else {
        panic!()
    };
    assert!(!call.effort.is_empty() && !call.beta.is_empty() && !call.schema.is_null());
    let Step::Claude { call } = j.answered(error(400, "fallbacks: not supported", None)) else {
        panic!()
    };
    assert!(call.effort.is_empty() && call.beta.is_empty() && !call.schema.is_null());
    let Step::Claude { call } = j.answered(error(400, "Schema is too complex", None)) else {
        panic!()
    };
    assert!(call.schema.is_null());
}

#[test]
fn broken_answers_get_one_repair() {
    let mut j = job(Provider::OpenRouter);
    j.start();
    let repair = body(&j.answered(chat("Sure, how about a harp?")));
    let messages = repair["messages"].as_array().unwrap();
    assert_eq!(messages.len(), 4);
    assert_eq!(
        messages[2],
        json!({"role": "assistant", "content": "Sure, how about a harp?"})
    );
    assert!(messages[3]["content"]
        .as_str()
        .unwrap()
        .contains("held no JSON"));
    assert_eq!(done(j.answered(good())).len(), 1);

    let mut j = job(Provider::OpenRouter);
    j.start();
    j.answered(chat("no"));
    assert_eq!(
        failed(j.answered(chat("still no"))),
        ProblemKind::Unreadable
    );

    // Claude says itself that it broke the format.
    let mut j = Job::new(ask(), Service::of(Provider::Claude), "k");
    j.start();
    let failed_format = Answer::Claude {
        stop_reason: Some("schema_enforcement_failed".into()),
        text: String::new(),
    };
    assert!(matches!(j.answered(failed_format), Step::Claude { .. }));
}

#[test]
fn a_change_nobody_hears_is_sent_back() {
    let timid =
        || chat(&json!({"say": "Darker.", "sounds": [sound("Embers Low", 49)]}).to_string());
    let mut j = job(Provider::OpenAi);
    j.start();
    let repair = body(&j.answered(timid()));
    let last = repair["messages"].as_array().unwrap().last().unwrap()["content"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        last.contains("cannot be told apart") && last.contains("Hz"),
        "{last}"
    );
    assert!(done(j.answered(good()))[0].macros[0] < 0.2);

    // Better a timid change than none.
    let mut j = job(Provider::OpenAi);
    j.start();
    j.answered(timid());
    assert_eq!(done(j.answered(Answer::TimedOut))[0].name, "Embers Low");
}

#[test]
fn a_new_name_alone_is_fine() {
    let mut a = ask();
    a.wish = "give it a better name".into();
    let tone = (a.current.macros[0] * 100.0).round() as i32;
    let mut service = Service::of(Provider::Custom);
    service.model = "m".into();
    let mut j = Job::new(a, service, "");
    j.start();
    let step = j.answered(chat(
        &json!({"say": "Here.", "sounds": [sound("Blue Lamp", tone)]}).to_string(),
    ));
    assert_eq!(done(step)[0].name, "Blue Lamp");
}

#[test]
fn never_more_ideas_than_asked_for() {
    let mut a = ask();
    a.ideas = 2;
    let mut service = Service::of(Provider::Custom);
    service.model = "m".into();
    let mut j = Job::new(a, service, "");
    j.start();
    let sounds = [sound("One", 10), sound("Two", 40), sound("Three", 90)];
    assert_eq!(
        done(j.answered(chat(&json!({"say": "", "sounds": sounds}).to_string()))).len(),
        2
    );
}

/// Both apps pass steps around as JSON.
#[test]
fn steps_and_answers_travel_as_json() {
    let mut j = job(Provider::OpenAi);
    let step = serde_json::to_value(j.start()).unwrap();
    assert_eq!(
        (&step["type"], &step["request"]["method"]),
        (&json!("http"), &json!("POST"))
    );
    assert!(step["request"]["timeoutSecs"].is_u64());
    let answer: Answer = serde_json::from_value(
        json!({"type": "http", "status": 200, "retryAfter": null, "body": "x"}),
    )
    .unwrap();
    assert!(matches!(answer, Answer::Http { status: 200, .. }));
    let claude = json!({"type": "claude", "stopReason": "end_turn", "text": "{}"});
    assert!(matches!(
        serde_json::from_value(claude).unwrap(),
        Answer::Claude { .. }
    ));
    assert_eq!(
        serde_json::from_value::<Answer>(json!({"type": "timedOut"})).unwrap(),
        Answer::TimedOut
    );
}

#[test]
fn the_players_own_guitar_stays_plugged_in() {
    use rh_model::{AmpKind, LiveParams, VoiceParams};
    let mut a = ask();
    a.current.layers.truncate(1);
    a.current.layers[0].voice = VoiceParams::Live(LiveParams::default());
    let mut service = Service::of(Provider::OpenAi);
    service.model = "some-model".into();
    let mut j = Job::new(a.clone(), service, "a key");
    let asked = body(&j.start()).to_string();
    assert!(asked.contains("own guitar is plugged"));
    let mut heavy = sound("Iron Gate", 50);
    heavy["shape"]["amp"] = json!("modern");
    heavy["macros"]["drive"] = json!(75);
    let sounds = done(j.answered(chat(
        &json!({"say": "Heavier.", "sounds": [heavy]}).to_string(),
    )));
    assert_eq!(sounds[0].layers, a.current.layers);
    assert_eq!(sounds[0].shape.amp, AmpKind::Modern);
}
