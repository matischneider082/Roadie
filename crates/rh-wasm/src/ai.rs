//! Sound design with language models, for the page or a worker of its own.
//!
//! `apps/web/src/core/ai/` calls these; everything is JSON in the camelCase forms of [`rh_ai`]. Reading an
//! answer plays every sound in memory to measure it, which takes a noticeable moment: use an instance in a
//! worker, so that the page stays smooth.
//!
//! A wish is a **job** with a handle. Every job function answers with `{ job, mode, step }`: the [`Step`]
//! says what to do next.
//!
//! Keys pass through these buffers on their way into request headers. [`rh_free`](crate::io::rh_free) lets go
//! of the buffers.

use crate::io::{json_input, reply, text, BAD_HANDLE};
use crate::Slab;
use rh_ai::{
    job::{Answer, Job, Step},
    listen::{self, Heard},
    prompt::{messages, system, Detail, Role},
    provider::{self, HttpRequest, ModelInfo, Problem, SchemaMode, Service},
    reply::read_reply,
    Ask, Reply,
};
use rh_model::Patch;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;

thread_local! {
    static JOBS: RefCell<Slab<Job>> = const { RefCell::new(Slab::new()) };
}

#[derive(Serialize)]
struct Progress {
    job: u32,
    mode: SchemaMode,
    step: Step,
}

/// Run `f` and write what it returns, or its reason for not doing so.
fn json_reply<T: Serialize>(f: impl FnOnce() -> Result<T, String>) -> i32 {
    reply(|out| serde_json::to_writer(out, &f()?).map_err(text))
}

fn with_job(handle: u32, f: impl FnOnce(&mut Job) -> Step) -> i32 {
    json_reply(|| {
        JOBS.with_borrow_mut(|jobs| {
            let job = jobs.get(handle).ok_or(BAD_HANDLE)?;
            let step = f(job);
            Ok(Progress {
                job: handle,
                mode: job.mode(),
                step,
            })
        })
    })
}

/// What a settings page shows about each service: a list of `ProviderInfo`.
#[no_mangle]
pub extern "C" fn rh_ai_catalogue() -> i32 {
    json_reply(|| Ok(provider::catalogue()))
}

#[derive(Deserialize)]
struct NewJob {
    ask: Ask,
    service: Service,
    key: String,
    /// The answer format that worked last time, if known.
    mode: Option<SchemaMode>,
}

/// Input: `{ ask, service, key, mode }`. Job reply. Free the job when it is done, failed or cancelled.
#[no_mangle]
pub extern "C" fn rh_ai_job_new(len: usize) -> i32 {
    let new: NewJob = match json_input(len) {
        Ok(new) => new,
        Err(reason) => return reply(|_| Err(reason)),
    };
    let mut job = Job::new(new.ask, new.service, &new.key);
    if let Some(mode) = new.mode {
        job = job.with_mode(mode);
    }
    let handle = JOBS.with_borrow_mut(|jobs| jobs.insert(job));
    with_job(handle, Job::start)
}

/// Input: JSON `Answer`. Job reply.
#[no_mangle]
pub extern "C" fn rh_ai_job_answered(job: u32, len: usize) -> i32 {
    match json_input::<Answer>(len) {
        Ok(answer) => with_job(job, |job| job.answered(answer)),
        Err(reason) => reply(|_| Err(reason)),
    }
}

/// Call after a `wait` step. Job reply.
#[no_mangle]
pub extern "C" fn rh_ai_job_waited(job: u32) -> i32 {
    with_job(job, Job::waited)
}

#[no_mangle]
pub extern "C" fn rh_ai_job_free(job: u32) {
    JOBS.with_borrow_mut(|jobs| jobs.remove(job));
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Call {
    service: Service,
    #[serde(default)]
    key: String,
    /// Of the response to read.
    #[serde(default)]
    status: u16,
    #[serde(default)]
    body: String,
    #[serde(default)]
    timed_out: bool,
}

/// Either what was asked for or what went wrong, both of which are answers.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum Outcome {
    Say(String),
    Models(Vec<ModelInfo>),
    Problem(Problem),
}

fn call<T: Serialize>(len: usize, f: impl FnOnce(Call) -> T) -> i32 {
    json_reply(|| Ok(f(json_input(len)?)))
}

/// Input: `{ service, key }`. Output: the `HttpRequest` that tries the key and address.
#[no_mangle]
pub extern "C" fn rh_ai_test_request(len: usize) -> i32 {
    call(len, |c| -> HttpRequest {
        provider::test_request(&c.service, &c.key)
    })
}

/// Input: `{ service, key, status, body }`. Output: `{ say }` or `{ problem }`.
#[no_mangle]
pub extern "C" fn rh_ai_read_test(len: usize) -> i32 {
    call(len, |c| {
        provider::read_test(&c.service, &c.key, c.status, &c.body)
            .map_or_else(Outcome::Problem, Outcome::Say)
    })
}

/// Input: `{ service, key }`. Output: the `HttpRequest` for the list of models.
#[no_mangle]
pub extern "C" fn rh_ai_models_request(len: usize) -> i32 {
    call(len, |c| -> HttpRequest {
        provider::models_request(&c.service, &c.key)
    })
}

/// Input: `{ service, key, status, body }`. Output: `{ models }` or `{ problem }`.
#[no_mangle]
pub extern "C" fn rh_ai_read_models(len: usize) -> i32 {
    call(len, |c| {
        provider::read_models(&c.service, &c.key, c.status, &c.body)
            .map_or_else(Outcome::Problem, Outcome::Models)
    })
}

/// Input: `{ service, timedOut }`. Output: the `Problem` when nothing came back.
#[no_mangle]
pub extern "C" fn rh_ai_unreachable(len: usize) -> i32 {
    call(len, |c| provider::unreachable(&c.service, c.timed_out))
}

#[derive(Serialize)]
struct Listening {
    heard: Heard,
    words: String,
}

/// Input: JSON `Patch`. Output: `{ heard, words }`.
#[no_mangle]
pub extern "C" fn rh_ai_hear(len: usize) -> i32 {
    json_reply(|| {
        let heard = listen::hear(&json_input::<Patch>(len)?);
        Ok(Listening {
            heard,
            words: heard.describe(),
        })
    })
}

#[derive(Deserialize)]
struct Pair {
    before: Patch,
    after: Patch,
}

#[derive(Serialize)]
struct Difference {
    audible: bool,
    words: String,
}

/// Input: `{ before, after }`, two patches. Output: `{ audible, words }`, e.g. "darker, slower attack".
#[no_mangle]
pub extern "C" fn rh_ai_compare(len: usize) -> i32 {
    json_reply(|| {
        let pair: Pair = json_input(len)?;
        let (before, after) = (listen::hear(&pair.before), listen::hear(&pair.after));
        Ok(Difference {
            audible: listen::audible(&before, &after),
            words: listen::compare(&before, &after),
        })
    })
}

/// Input: JSON `Patch`. Output: the same as loud as the factory sounds. Worth doing again once the
/// recordings a sound needs are there.
#[no_mangle]
pub extern "C" fn rh_ai_level(len: usize) -> i32 {
    json_reply(|| {
        let mut patch: Patch = json_input(len)?;
        listen::level(&mut patch)?;
        Ok(patch)
    })
}

/// Input wrapper for parsing a pasted chat-app reply through `rh_ai::reply::read_reply`.
#[derive(Deserialize)]
struct RawReply {
    text: String,
}

/// Serialized result returned by `rh_ai_read_reply`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum ParsedReply {
    Reply(Reply),
    Problem(Problem),
}

/// Input: `{ text }`. Output: `{ reply }` (validated & levelled) or `{ problem }`.
#[no_mangle]
pub extern "C" fn rh_ai_read_reply(len: usize) -> i32 {
    json_reply(|| {
        let raw: RawReply = json_input(len)?;
        Ok(match read_reply(&raw.text) {
            Ok(reply) => ParsedReply::Reply(reply),
            Err(err) => ParsedReply::Problem(Problem {
                kind: provider::ProblemKind::Unreadable,
                say: err.to_string(),
                link: String::new(),
                detail: err.problem,
                retry_after_secs: None,
            }),
        })
    })
}

/// Output wrapper carrying the complete copy/paste sound-design prompt string.
#[derive(Serialize)]
struct BuiltPrompt {
    prompt: String,
}

/// Input: JSON `Ask`. Output: `{ prompt }` ready to paste into Claude, ChatGPT, or Antigravity.
#[no_mangle]
pub extern "C" fn rh_ai_build_prompt(len: usize) -> i32 {
    json_reply(|| {
        let ask: Ask = json_input(len)?;
        let mut prompt = String::from(system(Detail::Full));
        prompt.push_str("\n\n---\n\n");
        for msg in messages(&ask) {
            let heading = match msg.role {
                Role::User => "Player",
                Role::Assistant => "Previous assistant reply",
            };
            prompt.push_str(heading);
            prompt.push_str(":\n");
            prompt.push_str(&msg.text);
            prompt.push_str("\n\n");
        }
        prompt.push_str("Return only one JSON object matching the schema.");
        Ok(BuiltPrompt { prompt })
    })
}
