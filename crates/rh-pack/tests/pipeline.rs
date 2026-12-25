//! From files on a server to a playable instrument, with recordings made up here.

use rh_dsp::samples::{read_pack, Delivery, Pack, Part, SampleSet};
use rh_pack::{
    audio::{write_wav, Audio},
    build, check, fetch,
    recipe::Recipe,
};
use sha1::{Digest, Sha1};
use sha2::Sha256;
use std::{
    collections::BTreeMap,
    f64::consts::TAU,
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    thread,
};

fn scratch(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("rh-pack-test-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

/// Removes a test's folder however the test ends.
struct Cleanup(PathBuf);
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn recipe(json: &str) -> Recipe {
    serde_json::from_str(json).unwrap_or_else(|e| panic!("{e}"))
}

/// A piano-like note, `cents` off, with hiss and silence before it.
fn note(key: f64, cents: f64, level: f64, bright: f64, secs: f64) -> Audio {
    let rate = 44_100.0;
    let hz = 440.0 * ((key + cents / 100.0 - 69.0) / 12.0).exp2();
    let mut seed = (key * 1000.0 + level * 77.0) as u32 | 1;
    let mut side = |turn: f64| -> Vec<f32> {
        (0..(secs * rate) as usize)
            .map(|i| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let hiss = 2e-5 * ((seed >> 8) as f64 / 8_388_608.0 - 1.0);
                let t = i as f64 / rate - 0.08;
                if t < 0.0 {
                    return hiss as f32;
                }
                let wave: f64 = (1..=12)
                    .map(|h| h as f64)
                    .filter(|h| h * hz < 18_000.0)
                    .map(|h| {
                        let fade = (-t * (0.6 + 0.25 * h) * (key / 60.0)).exp();
                        h.powf(-bright) * fade * (TAU * hz * h * t + turn * h).sin()
                    })
                    .sum();
                (0.3 * level * wave * (t / 0.002).min(1.0) + hiss) as f32
            })
            .collect()
    };
    let sides = vec![side(0.0), side(0.4)];
    Audio {
        rate: rate as f32,
        sides,
    }
}

const PIANO: &str = r##"{
    "id": "made-up-piano", "name": "Made-up piano", "category": "keys", "blurb": "For tests.",
    "author": "Nobody", "licence": "CC0", "home": "https://example.org",
    "sources": [{ "base": "http://x/", "files": [] }],
    "maps": [
        { "files": "(?<note>[A-G]#?\\d)_(?<layer>soft|hard)\\.wav$", "layers": ["soft", "hard"] },
        { "files": "up_(?<key>\\d+)\\.wav$", "part": "release" }
    ],
    "undampedFrom": 90,
    "sizeMb": SIZE
}"##;

/// Files named an octave too low, as some makers count.
fn write_piano(folder: &std::path::Path) {
    let names = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    for (i, key) in (45..=75).step_by(5).enumerate() {
        for (layer, level, bright) in [("soft", 0.12, 2.0), ("hard", 0.9, 1.1)] {
            // Unevenly recorded and never quite in tune.
            let uneven = [1.0, 0.7, 1.2, 0.9, 1.3, 0.8, 1.0][i];
            let cents = [12.0, -23.0, 5.0, 31.0, -8.0, 0.0, -17.0][i];
            let name = format!("{}{}_{layer}.wav", names[key % 12], key / 12 - 2);
            let audio = note(key as f64, cents, level * uneven, bright, 5.0);
            write_wav(&folder.join(name), &audio).unwrap();
        }
    }
    let thump = note(30.0, 0.0, 0.05, 3.0, 0.4);
    write_wav(&folder.join("up_60.wav"), &thump).unwrap();
}

fn same(a: &SampleSet, b: &SampleSet) {
    assert_eq!(
        (&a.info, &a.habits, a.zones.len()),
        (&b.info, &b.habits, b.zones.len())
    );
    for (a, b) in a.zones.iter().zip(&b.zones) {
        assert!(a.frames == b.frames, "the samples survive exactly");
        assert_eq!(
            (a.keys, a.vels, a.looped, a.part),
            (b.keys, b.vels, b.looped, b.part)
        );
        assert!((a.root - b.root).abs() < 1e-4 && (a.gain - b.gain).abs() < 1e-4);
    }
}

#[test]
fn builds_an_even_instrument_in_tune() {
    let folder = scratch("piano");
    let _cleanup = Cleanup(folder.clone());
    write_piano(&folder);
    let recipe_of = |mb: &str| recipe(&PIANO.replace("SIZE", mb));
    let built = build::build(&recipe_of("40"), &folder, &|_| {}).unwrap();
    println!("{:#?}", built.notes);
    assert!(
        built.notes.iter().any(|n| n.contains("+1 octaves")),
        "{:?}",
        built.notes
    );

    let notes: Vec<_> = built
        .set
        .zones
        .iter()
        .filter(|z| z.part == Part::Note)
        .collect();
    assert_eq!(notes.len(), 14);
    let exact = [45.12, 49.77, 55.05, 60.31, 64.92, 70.0, 74.83];
    for zone in &notes {
        let off = exact
            .iter()
            .map(|e| (zone.root - e).abs())
            .fold(9.0, f32::min);
        assert!(off < 0.02, "root {} is not one of {exact:?}", zone.root);
    }
    // Every key belongs to one recording of each layer.
    for key in 0..=127u8 {
        for vel in [10u8, 120] {
            let fits = |z: &&&rh_dsp::samples::Zone| {
                (z.keys[0]..=z.keys[1]).contains(&key) && (z.vels[0]..=z.vels[1]).contains(&vel)
            };
            assert_eq!(
                notes.iter().filter(fits).count(),
                1,
                "key {key}, velocity {vel}"
            );
        }
    }

    let set = read_pack(&built.pack).unwrap();
    same(&set, &built.set);
    let report = check::check(set);
    println!("{}\n{:#?}", report.text, report.warnings);
    let serious: Vec<_> = report
        .warnings
        .iter()
        .filter(|w| !w.contains("nearest recording"))
        .collect();
    assert!(serious.is_empty(), "{serious:#?}");
    report.draw(&folder.join("report.png")).unwrap();
    assert!(fs::metadata(folder.join("report.png")).unwrap().len() > 10_000);

    // A tight limit is met by looping the tails.
    let small = build::build(&recipe_of("1.6"), &folder, &|_| {}).unwrap();
    println!("{:#?}", small.notes);
    assert!(small.pack.len() < 1_700_000, "{}", small.pack.len());
    let looped = small
        .set
        .zones
        .iter()
        .filter(|z| z.looped.is_some() && z.fall > 0.0);
    assert!(looped.count() >= 10);
    let report = check::check(small.set);
    let serious: Vec<_> = report
        .warnings
        .iter()
        .filter(|w| !w.contains("nearest recording"))
        .collect();
    assert!(serious.is_empty(), "{serious:#?}");
}

#[test]
fn a_pack_can_arrive_in_pieces() {
    let folder = scratch("pieces");
    let _cleanup = Cleanup(folder.clone());
    write_piano(&folder);
    let recipe = recipe(&PIANO.replace("SIZE", "2"));
    let built = build::build(&recipe, &folder, &|_| {}).unwrap();
    let pack = Pack::open(&built.pack).unwrap();
    assert_eq!(pack.decoded_bytes(), built.set.bytes());
    let mut delivery = Delivery::new(pack.header_json()).unwrap();
    let (mut frames, mut bytes) = (vec![], vec![]);
    for i in 0..pack.zones() {
        pack.decode(i, &mut frames).unwrap();
        bytes.extend(frames.iter().flat_map(|x| x.to_le_bytes()));
    }
    for piece in bytes.chunks(100_002) {
        delivery.add(piece).unwrap();
    }
    assert!(delivery.add(&[0, 0]).is_err(), "no more is expected");
    same(&delivery.finish().unwrap(), &built.set);
    // Something missing is noticed.
    let mut delivery = Delivery::new(pack.header_json()).unwrap();
    delivery.add(&bytes[..1_000]).unwrap();
    assert!(delivery.finish().is_err());

    // Damage anywhere is reported and never a panic.
    let good = &built.pack;
    for cut in [0, 3, 8, 11, 12, 500, good.len() / 2, good.len() - 1] {
        assert!(read_pack(&good[..cut]).is_err(), "cut at {cut}");
    }
    let mut newer = good.clone();
    newer[4] = 9;
    assert!(read_pack(&newer).unwrap_err().contains("newer"));
    let mut broken = good.clone();
    let middle = broken.len() - 5_000;
    broken[middle..middle + 40].fill(0x5A);
    assert!(read_pack(&broken).is_err(), "FLAC notices");
}

// ---------------------------------------------------------------------------------------- fetching

/// A server that knows these files, honours ranges, and hangs up halfway through the first try of
/// anything called `flaky`.
struct Server {
    address: String,
    requests: Arc<AtomicUsize>,
}

fn serve(files: BTreeMap<String, Vec<u8>>) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let requests = Arc::new(AtomicUsize::new(0));
    let count = requests.clone();
    thread::spawn(move || {
        let mut flaked = false;
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            count.fetch_add(1, Ordering::SeqCst);
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let first = lines.next().and_then(|l| l.ok()).unwrap_or_default();
            let path = first.split(' ').nth(1).unwrap_or("").to_string();
            let mut from = 0;
            for line in lines.map_while(|l| l.ok()).take_while(|l| !l.is_empty()) {
                if let Some(range) = line.to_lowercase().strip_prefix("range: bytes=") {
                    from = range.trim_end_matches('-').parse().unwrap_or(0);
                }
            }
            let Some(body) = files.get(&path) else {
                let _ = stream.write_all(
                    b"HTTP/1.1 404 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
                continue;
            };
            if from >= body.len() && from > 0 {
                let _ = stream.write_all(
                    b"HTTP/1.1 416 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
                continue;
            }
            let part = &body[from..];
            let status = if from > 0 {
                "206 Partial Content"
            } else {
                "200 OK"
            };
            let range = if from > 0 {
                format!(
                    "Content-Range: bytes {from}-{}/{}\r\n",
                    body.len() - 1,
                    body.len()
                )
            } else {
                String::new()
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{range}Connection: close\r\n\r\n",
                part.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let send = if path.contains("flaky") && !flaked {
                part.len() / 2
            } else {
                part.len()
            };
            flaked |= path.contains("flaky");
            let _ = stream.write_all(&part[..send]);
        }
    });
    Server { address, requests }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn fetches_checks_resumes_and_does_not_ask_twice() {
    let folder = scratch("fetch");
    let _cleanup = Cleanup(folder.clone());
    let sound = |n: u8| {
        (0..200_000u32)
            .map(|i| (i as u8).wrapping_mul(n))
            .collect::<Vec<u8>>()
    };
    let blob = |bytes: &[u8]| {
        hex(&Sha1::digest(
            [format!("blob {}\0", bytes.len()).as_bytes(), bytes].concat(),
        ))
    };
    let large = sound(9);
    let pointer = format!(
        "version https://git-lfs.github.com/spec/v1\noid sha256:{}\nsize {}\n",
        hex(&Sha256::digest(&large)),
        large.len()
    )
    .into_bytes();
    let tree = format!(
        r#"{{"sha":"x","truncated":false,"tree":[
            {{"path":"Samples","type":"tree","sha":"0"}},
            {{"path":"Samples/A#3 v1.flac","type":"blob","sha":"{}","size":200000}},
            {{"path":"Samples/large.flac","type":"blob","sha":"{}","size":{}}},
            {{"path":"readme.md","type":"blob","sha":"0","size":3}}]}}"#,
        blob(&sound(3)),
        blob(&pointer),
        pointer.len()
    );
    let files = [
        ("/list/flaky.wav", sound(5)),
        ("/list/wrong.wav", sound(7)),
        (
            "/api/repos/some/piano/git/trees/0123abcd?recursive=1",
            tree.into_bytes(),
        ),
        ("/raw/some/piano/0123abcd/Samples/A%233%20v1.flac", sound(3)),
        ("/raw/some/piano/0123abcd/Samples/large.flac", pointer),
        (
            "/media/some/piano/0123abcd/Samples/large.flac",
            large.clone(),
        ),
    ];
    let server = serve(files.into_iter().map(|(p, b)| (p.to_string(), b)).collect());
    let at = &server.address;
    let hosts = fetch::Hosts {
        api: format!("{at}/api"),
        raw: format!("{at}/raw"),
        media: format!("{at}/media"),
    };
    let make = |sources: &str| {
        recipe(&format!(
            r#"{{ "id": "fetched", "name": "F", "category": "keys", "blurb": "", "author": "", "licence": "",
                 "home": "", "maps": [], "sources": [{sources}] }}"#
        ))
    };
    let github = r#"{ "github": "some/piano", "commit": "0123abcd", "files": "Samples/*.flac" }"#;
    let sum = hex(&Sha256::digest(sound(5)));
    let list = format!(
        r#"{{ "base": "{at}/list/", "files": [{{ "path": "flaky.wav", "sha256": "{sum}" }}] }}"#
    );
    let good = make(&format!("{github}, {list}"));

    // The first attempt at the flaky file breaks off; what arrived is kept and continued.
    let first = fetch::fetch(&good, &folder, &hosts, &|_| {});
    if first.is_err() {
        assert!(folder.join("fetched/flaky.wav.part").exists());
    }
    assert_eq!(fetch::fetch(&good, &folder, &hosts, &|_| {}), Ok(3));
    let read = |name: &str| fs::read(folder.join("fetched").join(name)).unwrap();
    assert!(read("Samples/A#3 v1.flac") == sound(3) && read("flaky.wav") == sound(5));
    assert!(read("Samples/large.flac") == large, "pointers are followed");
    assert_eq!(
        fetch::files(&folder.join("fetched")).unwrap(),
        ["Samples/A#3 v1.flac", "Samples/large.flac", "flaky.wav"]
    );
    let before = server.requests.load(Ordering::SeqCst);
    assert_eq!(fetch::fetch(&good, &folder, &hosts, &|_| {}), Ok(3));
    assert_eq!(
        server.requests.load(Ordering::SeqCst),
        before,
        "nothing is asked for twice"
    );

    // Wrong contents never get into the cache.
    let bad = make(&format!(
        r#"{{ "base": "{at}/list/", "files": [{{ "path": "wrong.wav", "size": 5 }}] }}"#
    ));
    assert!(fetch::fetch(&bad, &folder, &hosts, &|_| {})
        .unwrap_err()
        .contains("instead of 5"));
    assert!(
        !folder.join("fetched/wrong.wav").exists()
            && !folder.join("fetched/wrong.wav.part").exists()
    );
    let gone = make(&format!(
        r#"{{ "base": "{at}/", "files": [{{ "path": "gone.wav", "size": 5 }}] }}"#
    ));
    assert!(fetch::fetch(&gone, &folder, &hosts, &|_| {})
        .unwrap_err()
        .contains("404"));
    let unsure = make(&format!(
        r#"{{ "base": "{at}/", "files": [{{ "path": "gone.wav" }}] }}"#
    ));
    assert!(fetch::fetch(&unsure, &folder, &hosts, &|_| {})
        .unwrap_err()
        .contains("size or sha256"));
}
