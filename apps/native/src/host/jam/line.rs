//! One guest's WebSocket: text in, text out, and nobody waits for somebody slow.

use super::room::Room;
use futures_util::{SinkExt, Stream, StreamExt};
use rh_jam::{ConnId, Host, Outgoing};
use std::{net::IpAddr, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    time::{self, Instant},
};
use tokio_tungstenite::{
    tungstenite::{
        protocol::{Role, WebSocketConfig},
        Error, Message, Utf8Bytes,
    },
    WebSocketStream,
};

/// How patient a line is. Shorter in tests.
#[derive(Clone, Copy, Debug)]
pub struct Patience {
    /// Until the first message has to be there.
    pub hello: Duration,
    /// Between signs of life that we ask for.
    pub beat: Duration,
    /// Without any sign of life.
    pub silence: Duration,
    /// For one message to go out.
    pub sending: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            hello: Duration::from_secs(10),
            beat: Duration::from_secs(10),
            silence: Duration::from_secs(30),
            sending: Duration::from_secs(20),
        }
    }
}

/// For the other side to have read the last message before the connection is cut.
const GOODBYE: Duration = Duration::from_secs(2);
/// Frames of any kind, empty ones included, that a line may bring in [`WINDOW`]. Messages themselves are
/// counted more strictly by [`Host::receive`].
const MOST_FRAMES: u32 = 4000;
const WINDOW: Duration = Duration::from_secs(5);

/// Reports the end of a line whatever ends it, being aborted included.
struct Seat {
    room: Arc<Room>,
    conn: ConnId,
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.room.disconnect(self.conn);
    }
}

/// Carry messages until either side ends it.
pub async fn carry<S>(socket: S, room: Arc<Room>, from: IpAddr, patience: Patience)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let Some(conn) = room.connect(from) else {
        return;
    };
    let seat = Seat { room, conn };
    let limits = WebSocketConfig::default()
        .max_message_size(Some(Host::MAX_MESSAGE))
        .max_frame_size(Some(Host::MAX_MESSAGE))
        .read_buffer_size(16 * 1024);
    let socket = WebSocketStream::from_raw_socket(socket, Role::Server, Some(limits)).await;
    let (mut out, mut incoming) = socket.split();
    let said_all = tokio::select! {
        () = listen(&mut incoming, &seat, patience) => false,
        said_all = speak(&mut out, &seat, patience) => said_all,
    };
    // Their place at the door or in the band is free from here on.
    drop(seat);
    if said_all && time::timeout(GOODBYE, out.close()).await.is_ok() {
        // Cutting a connection with something unread in it would destroy our last message on its way.
        let rest = async { while let Some(Ok(_)) = incoming.next().await {} };
        let _ = time::timeout(GOODBYE, rest).await;
    }
}

/// Returns when the line is dead, or when the guest does what no guest's page would do.
async fn listen(
    incoming: &mut (impl Stream<Item = Result<Message, Error>> + Unpin),
    seat: &Seat,
    patience: Patience,
) {
    let hello_by = Instant::now() + patience.hello;
    let mut said_hello = false;
    let (mut window, mut frames) = (Instant::now(), 0);
    loop {
        let mut by = Instant::now() + patience.silence;
        if !said_hello {
            by = by.min(hello_by);
        }
        let Ok(Some(Ok(message))) = time::timeout_at(by, incoming.next()).await else {
            return;
        };
        if window.elapsed() > WINDOW {
            (window, frames) = (Instant::now(), 0);
        }
        frames += 1;
        if frames > MOST_FRAMES {
            return;
        }
        match message {
            Message::Text(text) if seat.room.receive(seat.conn, &text) => said_hello = true,
            Message::Ping(_) | Message::Pong(_) => {}
            // Too large, not text, or a goodbye.
            _ => return,
        }
    }
}

/// True when the session has said its last word to this guest, false when it could not be sent.
async fn speak(
    out: &mut (impl SinkExt<Message, Error = Error> + Unpin),
    seat: &Seat,
    patience: Patience,
) -> bool {
    let mut stirred = seat.room.stirred();
    let mut beat = time::interval(patience.beat);
    beat.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
    beat.reset();
    loop {
        stirred.borrow_and_update();
        while let Some(message) = seat.room.next_message(seat.conn) {
            let Outgoing::Text(text) = message else {
                return true;
            };
            let message = Message::Text(Utf8Bytes::from(&*text));
            let sent = time::timeout(patience.sending, out.send(message)).await;
            if !matches!(sent, Ok(Ok(()))) {
                return false;
            }
        }
        tokio::select! {
            changed = stirred.changed() => if changed.is_err() { return false },
            _ = beat.tick() => {
                let sent = time::timeout(patience.sending, out.send(Message::Ping(Default::default()))).await;
                if !matches!(sent, Ok(Ok(()))) {
                    return false;
                }
            }
        }
    }
}
