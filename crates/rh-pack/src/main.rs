//! Makes and inspects instrument packs. Development only; see `rh-pack help`.

use rh_dsp::samples::read_pack;
use rh_pack::{build, catalogue, check, fetch, recipe::Recipe, Result};
use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

const HELP: &str = "\
Turns recordings from the internet into the instrument packs the apps play.

  rh-pack fetch <recipe.json>... --cache <folder>
      Download the recordings a recipe names. Goes on where it stopped before.
  rh-pack build <recipe.json>... --cache <folder> [--out <folder>]
      Make <id>.rhpack from them, in assets/instruments unless told otherwise.
  rh-pack check <file.rhpack>... [--picture <folder>]
      Play every key and velocity, and report what is out of tune, uneven or missing.
  rh-pack label <recipe.json>... [--out <folder>]
      Give finished packs the name, description and credit of their recipes. Needs no recordings.
  rh-pack list [<folder>] [--catalog <file>] [--credits <file>]
      Show the packs in a folder; write the app's list of instruments and the credits from them.

The cache holds the original recordings, often gigabytes. Keep it outside the project.
";

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    match run(&words) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

/// The command line, taken apart.
struct Args {
    plain: Vec<PathBuf>,
    options: Vec<(String, PathBuf)>,
}

impl Args {
    fn new(words: &[String], known: &[&str]) -> Result<Self> {
        let mut args = Self {
            plain: vec![],
            options: vec![],
        };
        let mut words = words.iter();
        while let Some(word) = words.next() {
            match word.strip_prefix("--") {
                Some(name) if known.contains(&name) => {
                    let value = words.next().ok_or(format!("{word} needs a value"))?;
                    args.options.push((name.into(), value.into()));
                }
                Some(_) => return Err(format!("{word} is not an option here. See rh-pack help.")),
                None => args.plain.push(word.into()),
            }
        }
        Ok(args)
    }
    fn option(&self, name: &str) -> Option<&Path> {
        let found = self.options.iter().find(|(n, _)| n == name);
        found.map(|(_, value)| value.as_path())
    }
    fn some(&self, what: &str) -> Result<&[PathBuf]> {
        if self.plain.is_empty() {
            return Err(format!("Name at least one {what}. See rh-pack help."));
        }
        Ok(&self.plain)
    }
}

fn run(words: &[String]) -> Result<()> {
    let Some((command, rest)) = words.split_first() else {
        print!("{HELP}");
        return Ok(());
    };
    match command.as_str() {
        "fetch" => fetch_all(&Args::new(rest, &["cache"])?),
        "build" => build_all(&Args::new(rest, &["cache", "out"])?),
        "check" => check_all(&Args::new(rest, &["picture"])?),
        "label" => label_all(&Args::new(rest, &["out"])?),
        "list" => list(&Args::new(rest, &["catalog", "credits"])?),
        "help" | "--help" | "-h" => {
            print!("{HELP}");
            Ok(())
        }
        other => Err(format!("{other} is not a command. See rh-pack help.")),
    }
}

fn say(text: &str) {
    println!("{text}");
}

fn cache(args: &Args) -> Result<&Path> {
    args.option("cache")
        .ok_or("Say where to keep the recordings with --cache <folder>.".into())
}

fn write(path: &Path, bytes: impl AsRef<[u8]>) -> Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    // In one go, so that an app that opens the file never sees half of it.
    let mut new = path.as_os_str().to_owned();
    new.push(".new");
    let new = PathBuf::from(new);
    fs::write(&new, bytes)
        .and_then(|()| fs::rename(&new, path))
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn fetch_all(args: &Args) -> Result<()> {
    let cache = cache(args)?;
    for path in args.some("recipe")? {
        fetch::fetch(&Recipe::read(path)?, cache, &fetch::Hosts::default(), &say)?;
    }
    Ok(())
}

fn build_all(args: &Args) -> Result<()> {
    let cache = cache(args)?;
    let out = args
        .option("out")
        .unwrap_or(Path::new("assets/instruments"));
    for path in args.some("recipe")? {
        let recipe = Recipe::read(path)?;
        let built = build::build(&recipe, &fetch::folder(cache, &recipe), &say)?;
        let file = out.join(format!("{}.rhpack", recipe.id));
        write(&file, &built.pack)?;
        built.notes.iter().for_each(|n| println!("  note: {n}"));
        println!(
            "  {} ({:.1} MB)",
            file.display(),
            built.pack.len() as f32 / 1e6
        );
    }
    Ok(())
}

fn check_all(args: &Args) -> Result<()> {
    for path in args.some("pack")? {
        let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let start = std::time::Instant::now();
        let set = read_pack(&bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        let secs = start.elapsed().as_secs_f32();
        let report = check::check(set);
        println!("{}\ndecoded in {secs:.2} s", report.text);
        report
            .warnings
            .iter()
            .for_each(|w| println!("warning: {w}"));
        println!("{} warnings\n", report.warnings.len());
        if let (Some(folder), Some(stem)) = (args.option("picture"), path.file_stem()) {
            fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
            report.draw(&folder.join(stem).with_extension("png"))?;
        }
    }
    Ok(())
}

/// The packs keep their recordings; only what they say about themselves changes.
fn label_all(args: &Args) -> Result<()> {
    let usual = Path::new("assets/instruments");
    let folder = args.option("out").unwrap_or(usual);
    for path in args.some("recipe")? {
        let recipe = Recipe::read(path)?;
        let file = folder.join(format!("{}.rhpack", recipe.id));
        let old = fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let new = catalogue::relabel(&old, &recipe).map_err(|e| format!("{}: {e}", recipe.id))?;
        if new == old {
            println!("{} says so already", recipe.id);
        } else {
            write(&file, &new)?;
            println!("{}: {}", recipe.id, recipe.credit());
        }
    }
    Ok(())
}

fn list(args: &Args) -> Result<()> {
    let usual = PathBuf::from("assets/instruments");
    let packs = catalogue::packs(args.plain.first().unwrap_or(&usual))?;
    for pack in &packs {
        let info = pack.info();
        println!(
            "{:<24} {:<28} {:>5.1} MB, {:>4.0} MB in memory, {:>4} recordings, keys {}-{}",
            info.id,
            info.name,
            info.size_mb,
            pack.decoded_bytes() as f32 / 1e6,
            pack.zones(),
            info.low_key,
            info.high_key
        );
    }
    let infos: Vec<_> = packs.iter().map(|p| p.info()).collect();
    if let Some(path) = args.option("catalog") {
        write(path, catalogue::catalogue(&infos)?)?;
    }
    if let Some(path) = args.option("credits") {
        write(path, catalogue::credits(&infos))?;
    }
    Ok(())
}
