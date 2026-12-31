use crate::{NAME, startup};
use serde_json::Value;
use std::{
    error::Error,
    fmt::Write as _,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use ureq::Agent;
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

const LATEST: &str = "https://api.github.com/repos/Seiori/mosgi-replay/releases/latest";
const SETUP: &str = "Mosgi-Replay-Setup.exe";
const UNINSTALLER: &str = "unins000.exe";
const RUNNING: &str = "running.exe";
const UNFINISHED: &str = "unfinished";
const LONGEST_WAIT: Duration = Duration::from_secs(30);
const PIECE: u64 = 1 << 20;

type Problem = Box<dyn Error + Send + Sync>;

#[derive(Clone)]
pub struct Update {
    pub version: String,
    setup: PathBuf,
}

impl Update {
    pub fn install(&self, hidden: bool) -> io::Result<()> {
        let running = self.setup.with_file_name(RUNNING);
        fs::rename(&self.setup, &running)?;
        let mut setup = Command::new(running);
        setup.arg(if hidden { "/VERYSILENT" } else { "/SILENT" });
        setup.args(["/SUPPRESSMSGBOXES", "/NORESTART"]);
        setup.arg(format!("/reopen={}", std::env::current_exe()?.display()));
        if hidden {
            setup.arg(format!("/with={}", startup::HIDDEN));
        }
        setup.spawn().map(drop)
    }
}

pub fn is_installed() -> bool {
    std::env::current_exe().is_ok_and(|program| program.with_file_name(UNINSTALLER).exists())
}

pub fn waiting(folder: &Path) -> Option<Update> {
    let mut newest: Option<Update> = None;
    for file in fs::read_dir(folder).ok()?.flatten() {
        let setup = file.path();
        let version = setup
            .file_stem()
            .and_then(|name| name.to_str()?.strip_prefix(NAME))
            .map(|version| version.trim().to_owned())
            .filter(|version| numbers(version) > numbers(env!("CARGO_PKG_VERSION")));
        let Some(version) = version else {
            let _ = fs::remove_file(setup);
            continue;
        };
        if newest
            .as_ref()
            .is_none_or(|newest| numbers(&version) > numbers(&newest.version))
        {
            newest = Some(Update { version, setup });
        }
    }
    newest
}

pub fn fetch(folder: &Path, busy: &AtomicBool) -> Result<Option<Update>, Problem> {
    let agent: Agent = Agent::config_builder()
        .https_only(true)
        .timeout_connect(Some(LONGEST_WAIT))
        .timeout_recv_response(Some(LONGEST_WAIT))
        .timeout_per_read(Some(LONGEST_WAIT))
        .build()
        .into();
    let release = agent.get(LATEST).call()?.body_mut().read_to_string()?;
    let release: Value = serde_json::from_str(&release)?;
    let version = release["tag_name"].as_str().unwrap_or_default();
    let version = version.trim_start_matches('v').to_owned();
    let found = waiting(folder);
    let known = found
        .as_ref()
        .map_or(env!("CARGO_PKG_VERSION"), |found| &found.version);
    if numbers(&version) <= numbers(known) {
        return Ok(found);
    }
    let setup = release["assets"]
        .as_array()
        .and_then(|files| files.iter().find(|file| file["name"] == SETUP))
        .ok_or("the release has no setup file")?;
    let address = setup["browser_download_url"].as_str().unwrap_or_default();
    let mut download = agent.get(address).call()?.into_body().into_reader();
    let mut contents = Vec::new();
    while download.by_ref().take(PIECE).read_to_end(&mut contents)? > 0 {
        if busy.load(Ordering::Relaxed) {
            return Err("a game started".into());
        }
    }
    if setup["digest"].as_str() != Some(&digest(&contents)?) {
        return Err("the setup file arrived damaged".into());
    }
    fs::create_dir_all(folder)?;
    let unfinished = folder.join(UNFINISHED);
    let setup = folder.join(format!("{NAME} {version}.exe"));
    fs::write(&unfinished, contents)?;
    fs::rename(unfinished, &setup)?;
    Ok(Some(Update { version, setup }))
}

fn digest(contents: &[u8]) -> Result<String, Problem> {
    let mut hash = [0; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, contents, &mut hash) }.ok()?;
    let mut text = String::from("sha256:");
    for byte in hash {
        write!(text, "{byte:02x}")?;
    }
    Ok(text)
}

fn numbers(version: &str) -> Option<Vec<u32>> {
    version.split('.').map(|part| part.parse().ok()).collect()
}
