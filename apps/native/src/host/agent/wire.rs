//! What `roadie-mcp` and the running app say to each other through the pipe or socket: one JSON message
//! per line. The program introduces itself with a [`Hello`], the app answers with a [`Greeting`], and from
//! then on every [`Request`] gets an [`Answer`]. The connection stays open, so the app knows who is there.

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::{io, time::Duration};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt},
    time,
};

/// Both sides must have the same number. They are built together, but an AI app may still be running the
/// program from before an update.
pub const VERSION: u32 = 1;
/// Sounds and short phrases are far smaller.
pub const LONGEST_REQUEST: usize = 1 << 20;
/// Room for a picture.
pub const LONGEST_ANSWER: usize = 8 << 20;
/// How long the rest of a line may take once it has begun.
const LINE_TIME: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hello {
    pub v: u32,
    /// The AI app's name for people.
    pub client: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Greeting {
    Welcome,
    /// The player has not switched the link on. The app hangs up after this.
    SwitchedOff,
    /// The program is from another version of the app. The app hangs up after this.
    Outdated,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub id: u64,
    pub tool: String,
    pub args: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Numbered {
    pub id: u64,
    pub answer: Answer,
}

/// What a tool has to say.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Answer {
    /// Words or JSON. The only text there is, because AI apps differ in which other parts they show a model.
    pub text: String,
    /// A PNG in base64.
    pub picture: Option<String>,
    /// Structured JSON payload rendered by MCP Apps and ChatGPT Apps SDK widgets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub structured: Option<Value>,
    /// `ui://roadie/*` template URI binding this result to an interactive card.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card_uri: Option<String>,
    pub error: bool,
}

impl Answer {
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    /// Something went wrong; the text is written for the model.
    pub fn problem(text: impl Into<String>) -> Self {
        Self {
            error: true,
            ..Self::text(text)
        }
    }
}

/// A name from another program, made fit for a notice.
pub fn short_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let words: Vec<&str> = clean.split_whitespace().collect();
    words
        .join(" ")
        .chars()
        .take(40)
        .collect::<String>()
        .trim_end()
        .into()
}

/// The next message, however long it takes to begin. `None` when the other side has hung up.
pub async fn hear<T: DeserializeOwned>(
    from: &mut (impl AsyncBufRead + Unpin),
    longest: usize,
) -> io::Result<Option<T>> {
    if from.fill_buf().await?.is_empty() {
        return Ok(None);
    }
    let line = time::timeout(LINE_TIME, rest_of_line(from, longest))
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
    Ok(Some(serde_json::from_slice(&line)?))
}

async fn rest_of_line(
    from: &mut (impl AsyncBufRead + Unpin),
    longest: usize,
) -> io::Result<Vec<u8>> {
    let mut line = Vec::new();
    loop {
        let part = from.fill_buf().await?;
        if part.is_empty() {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let end = part.iter().position(|b| *b == b'\n');
        let taken = end.unwrap_or(part.len());
        if line.len() + taken > longest {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "message too long",
            ));
        }
        line.extend_from_slice(&part[..taken]);
        from.consume(end.map_or(taken, |e| e + 1));
        if end.is_some() {
            return Ok(line);
        }
    }
}

pub async fn say(to: &mut (impl AsyncWrite + Unpin), message: &impl Serialize) -> io::Result<()> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    let sending = async {
        to.write_all(&line).await?;
        to.flush().await
    };
    time::timeout(LINE_TIME, sending)
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;
    use tokio::io::BufReader;

    fn run<T>(work: impl Future<Output = T>) -> T {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build();
        runtime.unwrap().block_on(work)
    }

    #[test]
    fn messages_arrive_whole_and_in_order() {
        run(async {
            let mut sent = Vec::new();
            for id in 0..3 {
                let args = serde_json::json!({"name": "two\nlines"});
                say(
                    &mut sent,
                    &Request {
                        id,
                        tool: "t".into(),
                        args,
                    },
                )
                .await
                .unwrap();
            }
            // A tiny buffer, so that every message comes in pieces.
            let mut from = BufReader::with_capacity(5, &sent[..]);
            for id in 0..3 {
                let got: Request = hear(&mut from, 1000).await.unwrap().unwrap();
                assert_eq!(
                    (got.id, &got.args["name"]),
                    (id, &Value::from("two\nlines"))
                );
            }
            assert_eq!(hear::<Request>(&mut from, 1000).await.unwrap(), None);
        });
    }

    #[test]
    fn what_is_too_long_cut_off_or_no_message_is_an_error() {
        run(async {
            for (bytes, longest) in [
                (&b"\"0123456789\"\n"[..], 5),
                (b"\"no end\"", 100),
                (b"{ half\n", 100),
                (b"\xff\xfe\n", 100),
            ] {
                assert!(hear::<Value>(&mut BufReader::new(bytes), longest)
                    .await
                    .is_err());
            }
        });
    }
}
