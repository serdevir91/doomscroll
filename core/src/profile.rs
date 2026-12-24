//! The user's own Doomscroll profile. It lives in one file on the phone.

use crate::mixer::Mixer;
use crate::site::Site;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};

const MAX_HISTORY: usize = 500;
const MAX_LIST: usize = 2000;
const DAY_MS: u64 = 86_400_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Video {
    pub site: Option<Site>,
    pub url: String,
    pub author: String,
    pub caption: String,
    pub poster: String,
    /// When it was watched, liked or saved, in ms.
    pub at: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stats {
    pub videos: u64,
    pub seconds: f64,
}

/// One signed-in account of a site. Number 0 uses the app's own cookie store,
/// every other number has a store of its own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Account {
    pub id: u32,
    /// The user's name on the site, when the site shows it.
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Accounts {
    pub active: u32,
    pub list: Vec<Account>,
}

impl Default for Accounts {
    fn default() -> Self {
        Accounts { active: 0, list: vec![Account::default()] }
    }
}

impl Accounts {
    /// Number for a new account.
    pub fn next(&self) -> u32 {
        self.list.iter().map(|a| a.id).max().map_or(0, |m| m + 1)
    }

    pub fn add(&mut self, id: u32) {
        self.list.push(Account { id, name: String::new() });
        self.active = id;
    }

    /// The last account stays as an empty place for the next sign-in.
    pub fn remove(&mut self, id: u32) {
        self.list.retain(|a| a.id != id);
        if self.list.is_empty() {
            self.list.push(Account { id, name: String::new() });
        }
        if !self.list.iter().any(|a| a.id == self.active) {
            self.active = self.list[0].id;
        }
    }

    pub fn name(&self) -> &str {
        self.list.iter().find(|a| a.id == self.active).map_or("", |a| &a.name)
    }

    /// Returns true when the name is new.
    pub fn rename(&mut self, name: &str) -> bool {
        let active = self.active;
        match self.list.iter_mut().find(|a| a.id == active) {
            Some(a) if a.name != name => {
                a.name = name.into();
                true
            }
            _ => false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub handle: String,
    pub bio: String,
    /// Index of the avatar colour.
    pub color: u8,
    pub since: u64,
    pub ready: bool,
    pub theme: String,
    pub muted: bool,
    pub mixer: Mixer,
    pub stats: BTreeMap<Site, Stats>,
    /// Watched seconds per local day number.
    pub days: BTreeMap<u64, f64>,
    pub liked: Vec<Video>,
    pub saved: Vec<Video>,
    pub history: Vec<Video>,
    pub accounts: BTreeMap<Site, Accounts>,
    /// Last searches, newest first.
    pub searches: Vec<String>,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            name: String::new(),
            handle: String::new(),
            bio: String::new(),
            color: 0,
            since: 0,
            ready: false,
            theme: "system".into(),
            muted: false,
            mixer: Mixer::default(),
            stats: BTreeMap::new(),
            days: BTreeMap::new(),
            liked: vec![],
            saved: vec![],
            history: vec![],
            accounts: BTreeMap::new(),
            searches: vec![],
        }
    }
}

impl Profile {
    pub fn load(file: &Path, now: u64) -> Profile {
        let read = |p: &Path| fs::read(p).ok().and_then(|b| serde_json::from_slice::<Profile>(&b).ok());
        let mut p = read(file).or_else(|| read(&file.with_extension("bak"))).unwrap_or_default();
        if p.since == 0 {
            p.since = now;
        }
        p.mixer.complete();
        p
    }

    pub fn searched(&mut self, words: &str) {
        self.searches.retain(|s| s.to_lowercase() != words.to_lowercase());
        self.searches.insert(0, words.into());
        self.searches.truncate(12);
    }

    pub fn watched(&mut self, v: Video, seconds: f64, day: u64) {
        if let Some(site) = v.site {
            let s = self.stats.entry(site).or_default();
            s.videos += 1;
            s.seconds += seconds;
        }
        *self.days.entry(day).or_default() += seconds;
        while self.days.len() > 400 {
            self.days.pop_first();
        }
        if !v.url.is_empty() {
            put(&mut self.history, v, MAX_HISTORY);
        }
    }

    /// Days in a row with watched videos, counting back from today or yesterday.
    pub fn streak(&self, today: u64) -> u32 {
        let last = if self.days.contains_key(&today) { today } else { today.saturating_sub(1) };
        (0..=last).rev().take_while(|d| self.days.contains_key(d)).count() as u32
    }

    pub fn has(list: &[Video], url: &str) -> bool {
        !url.is_empty() && list.iter().any(|v| v.url == url)
    }

    /// Adds or removes; returns true when the video is now in the list.
    pub fn toggle(list: &mut Vec<Video>, v: Video) -> bool {
        if let Some(i) = list.iter().position(|x| x.url == v.url) {
            list.remove(i);
            return false;
        }
        put(list, v, MAX_LIST);
        true
    }
}

/// Writes a new file first, so a crash never leaves half a profile.
fn store(file: &Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = file.with_extension("tmp");
    let mut f = fs::File::create(&tmp)?;
    f.write_all(data)?;
    f.sync_all()?;
    if file.exists() {
        fs::rename(file, file.with_extension("bak"))?;
    }
    fs::rename(&tmp, file)
}

/// Writes the profile on its own thread: a write takes long enough to be seen in a swipe.
pub struct Writer {
    jobs: Sender<Vec<u8>>,
    failed: Arc<AtomicBool>,
}

impl Writer {
    pub fn new(file: PathBuf) -> Writer {
        let (jobs, inbox) = channel::<Vec<u8>>();
        let failed = Arc::new(AtomicBool::new(false));
        let flag = failed.clone();
        std::thread::spawn(move || {
            for data in inbox {
                flag.store(store(&file, &data).is_err(), Ordering::Relaxed);
            }
        });
        Writer { jobs, failed }
    }

    pub fn save(&self, p: &Profile) {
        let sent = serde_json::to_vec(p).is_ok_and(|data| self.jobs.send(data).is_ok());
        if !sent {
            self.failed.store(true, Ordering::Relaxed);
        }
    }

    /// True once after a write that did not work.
    pub fn failed(&self) -> bool {
        self.failed.swap(false, Ordering::Relaxed)
    }
}

/// Local day number.
pub fn day(now: u64, offset_min: i32) -> u64 {
    now.saturating_add_signed(i64::from(offset_min) * 60_000) / DAY_MS
}

/// Newest first, each video once.
fn put(list: &mut Vec<Video>, v: Video, max: usize) {
    list.retain(|x| x.url != v.url);
    list.insert(0, v);
    list.truncate(max);
}

/// A handle in the form the sites use: a-z, 0-9, `_` and `.`.
pub fn clean_handle(s: &str) -> String {
    s.trim()
        .trim_start_matches('@')
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'ı' => 'i',
            'ş' => 's',
            'ğ' => 'g',
            'ç' => 'c',
            'ö' => 'o',
            'ü' => 'u',
            ' ' | '-' => '_',
            c => c,
        })
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'))
        .take(24)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn video(url: &str) -> Video {
        Video { site: Some(Site::Reels), url: url.into(), ..Video::default() }
    }

    #[test]
    fn survives_a_broken_file() {
        let dir = std::env::temp_dir().join(format!("ds-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("profile.json");
        let mut p = Profile::load(&file, 5);
        assert_eq!(p.since, 5);
        p.name = "Ada".into();
        p.watched(video("u"), 12.0, 3);
        store(&file, &serde_json::to_vec(&p).unwrap()).unwrap();
        store(&file, &serde_json::to_vec(&p).unwrap()).unwrap();
        fs::write(&file, br#"{"mixer":{"boost":{},"score":{}}}"#).unwrap();
        assert_eq!(Profile::load(&file, 9).mixer.boost.len(), 3, "a missing site is filled in");
        fs::write(&file, b"{broken").unwrap();
        let back = Profile::load(&file, 9);
        assert_eq!((back.name.as_str(), back.since, back.history.len()), ("Ada", 5, 1));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn counts_the_streak() {
        let mut p = Profile::default();
        for d in [10, 11, 12, 14] {
            p.watched(video("x"), 1.0, d);
        }
        assert_eq!((p.streak(12), p.streak(13), p.streak(14), p.streak(16)), (3, 3, 1, 0));
        assert_eq!(p.history.len(), 1);
    }

    #[test]
    fn toggles_lists() {
        let mut l = vec![];
        assert!(Profile::toggle(&mut l, video("a")));
        assert!(!Profile::toggle(&mut l, video("a")));
        assert!(l.is_empty());
    }

    #[test]
    fn makes_handles() {
        assert_eq!(clean_handle(" @Işık Öz-1! "), "isik_oz_1");
    }

    #[test]
    fn day_follows_the_time_zone() {
        assert_eq!(day(DAY_MS - 1, 0), 0);
        assert_eq!(day(DAY_MS - 1, 180), 1);
    }
}
