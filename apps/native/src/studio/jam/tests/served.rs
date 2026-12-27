//! The host for `apps/web/test/guests`: real browsers join the session that runs here.
//!
//! Orders come in as lines, and how things stand goes out as lines of JSON behind [`MARK`]. It ends with its input,
//! so nothing is left behind when the other side stops.

use super::*;
use std::{io::BufRead, sync::mpsc};

const MARK: &str = "STATE ";
const EVERY: Duration = Duration::from_millis(100);
const RATE: f64 = 48_000.0;
const BLOCK: f64 = 128.0;

fn orders() -> mpsc::Receiver<String> {
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if send.send(line).is_err() {
                return;
            }
        }
    });
    receive
}

fn carry_out(studio: &mut Studio, order: &str) {
    let (what, about) = order.split_once(' ').unwrap_or((order, ""));
    let player = |studio: &Studio| {
        let named = studio.jam().players().iter().find(|p| p.name == about);
        named
            .unwrap_or_else(|| panic!("nobody is called {about}"))
            .id
    };
    match what {
        "let-in" => {
            let knocks: Vec<u64> = studio.jam().waiting().iter().map(|k| k.id).collect();
            knocks.into_iter().for_each(|knock| studio.let_in(knock));
        }
        "remove" => studio.remove_player(player(studio)),
        "listen" => studio.set_player_rights(player(studio), Rights::Listen),
        "play" => studio.set_player_rights(player(studio), Rights::Play),
        "start" | "stop" => studio.dispatch(Action::PlayStop),
        "record" => studio.dispatch(Action::ToggleRecord),
        "note-on" => studio.touch_on(1, about.parse().unwrap(), 100, 0),
        "note-off" => studio.touch_off(1),
        "end" => studio.end_session(),
        _ => panic!("no such order: {order}"),
    }
}

fn how_it_stands(studio: &Studio) -> serde_json::Value {
    let jam = studio.jam();
    let link = match jam.link(LinkKind::SameWifi) {
        LinkState::On(invitation) => Some(&invitation.address),
        _ => None,
    };
    let players = jam.players().iter().map(|p| {
        json!({
            "id": p.id,
            "name": p.name,
            "track": p.track,
            "away": p.quality == LinkQuality::Away,
            "delay": p.delay_ms,
            "makesSound": p.makes_sound,
        })
    });
    let status = studio.status();
    let tracks = studio.view().project.tracks.iter().map(|track| {
        let live = status.tracks.iter().find(|t| t.id == track.id);
        let notes = track.regions.iter().flat_map(|r| &r.notes);
        json!({
            "id": track.id,
            "peak": live.map_or(0.0, |t| t.peak),
            "keys": notes.map(|n| n.key).collect::<Vec<_>>(),
        })
    });
    json!({
        "link": link,
        "live": jam.is_live(),
        "waiting": jam.waiting().iter().map(|k| &k.name).collect::<Vec<_>>(),
        "players": players.collect::<Vec<_>>(),
        "tracks": tracks.collect::<Vec<_>>(),
        "armed": studio.view().armed,
        "song": status.state,
        "tick": status.tick,
    })
}

#[test]
#[ignore = "waits for the browsers of apps/web/test/guests"]
fn a_session_for_the_browser_tests() {
    let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    assert!(
        project.join("../web/dist/index.html").is_file(),
        "npm run build comes first"
    );
    let mut bench = Bench::new("jam-served");
    let mut setup = Setup {
        pages: || {
            let project = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let packs = project.join("assets/instruments");
            Pages::from_folders(&project.join("apps/web/dist"), Some(&packs)).ok()
        },
        limits: Default::default(),
        ..setup("served")
    };
    // They are all on this computer.
    setup.limits.per_address = usize::MAX;
    bench.studio().jam.setup = Some(setup);
    bench.studio().set_host_name("Sam");
    let mut metronome = bench.studio().view().project.metronome;
    metronome.count_in_bars = 0;
    bench.studio().dispatch(Action::SetMetronome { metronome });
    bench.studio().start_session(LinkKind::SameWifi);

    let orders = orders();
    let start = Instant::now();
    let (mut rendered, mut said) = (0.0, None::<Instant>);
    loop {
        // As fast as real time and no faster, because the browsers' clocks run along.
        let due = start.elapsed().as_secs_f64() * RATE;
        let blocks = ((due - rendered) / BLOCK).clamp(0.0, 64.0) as usize;
        bench.run(blocks);
        rendered = f64::max(rendered + blocks as f64 * BLOCK, due - 64.0 * BLOCK);
        loop {
            match orders.try_recv() {
                Ok(order) => carry_out(bench.studio(), order.trim()),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        }
        if said.is_none_or(|said| said.elapsed() >= EVERY) {
            said = Some(Instant::now());
            println!("{MARK}{}", how_it_stands(bench.studio()));
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}
