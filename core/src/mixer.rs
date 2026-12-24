//! Decides which site shows the next video.
//!
//! Each site keeps its own recommendation engine. The mixer learns how much the
//! user enjoys each site, and looks at the videos that wait on the sites: the
//! one that fits the user's tags and creators best is the most likely pick.

use crate::site::Site;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Weight of the newest video in a running score.
const LEARNING_RATE: f64 = 0.12;
/// No enabled site falls below this share, so it can win the user back.
const MIN_SHARE: f64 = 0.12;
/// The same site never shows more than this many videos in a row.
const MAX_STREAK: u32 = 2;
/// Another site can slide in at once, so the site on screen wins less often.
const AGAIN: f64 = 0.4;
/// Tags and creators kept; the least used are dropped.
const MAX_TOPICS: usize = 400;
const START: f64 = 0.5;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Topic {
    pub score: f64,
    pub seen: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Mixer {
    pub score: BTreeMap<Site, f64>,
    /// User preference from settings: 0 (off) to 2 (double).
    pub boost: BTreeMap<Site, f64>,
    /// `#tag` and `site@creator`.
    pub topics: BTreeMap<String, Topic>,
    #[serde(skip)]
    last: Option<Site>,
    #[serde(skip)]
    streak: u32,
}

impl Default for Mixer {
    fn default() -> Self {
        Mixer {
            score: Site::ALL.map(|s| (s, START)).into(),
            boost: Site::ALL.map(|s| (s, 1.0)).into(),
            topics: BTreeMap::new(),
            last: None,
            streak: 0,
        }
    }
}

impl Mixer {
    /// A stored mix may miss a site; without this the app could never start again.
    pub fn complete(&mut self) {
        for s in Site::ALL {
            self.score.entry(s).or_insert(START);
            self.boost.entry(s).or_insert(1.0);
        }
    }
}

/// Enjoyment of one video, 0 to 1.
pub fn rate(watched: f64, duration: f64, liked: bool) -> f64 {
    if liked {
        return 1.0;
    }
    if watched < 2.0 {
        return 0.0;
    }
    // Long videos are not punished: 30 s of attention counts as a full watch.
    let target = if duration > 0.0 { duration.min(30.0) } else { 15.0 };
    (watched / target).clamp(0.0, 1.0)
}

/// Topics of a video: its hashtags and its creator.
pub fn topics_of(site: Site, author: &str, caption: &str) -> Vec<String> {
    let mut out: Vec<String> = caption
        .split(|c: char| c.is_whitespace() || c == ',')
        .flat_map(|w| w.split('#').skip(1))
        .map(|t| t.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase())
        .filter(|t| !t.is_empty() && !is_noise(t))
        .map(|t| format!("#{t}"))
        .collect();
    if !author.is_empty() {
        out.push(format!("{}@{}", site.name(), author.to_lowercase()));
    }
    out.sort();
    out.dedup();
    out
}

/// Tags that creators add for reach; they say nothing about the video.
fn is_noise(tag: &str) -> bool {
    const NOISE: [&str; 16] = [
        "fyp",
        "foryou",
        "foryoupage",
        "fypage",
        "viral",
        "shorts",
        "short",
        "reels",
        "reel",
        "explore",
        "trending",
        "tiktok",
        "youtubeshorts",
        "keşfet",
        "kesfet",
        "keşfetteyiz",
    ];
    NOISE.contains(&tag) || tag.starts_with("fyp") || tag.starts_with("viral")
}

impl Mixer {
    pub fn learn(&mut self, site: Site, topics: &[String], rating: f64) {
        let s = self.score.entry(site).or_insert(START);
        *s += LEARNING_RATE * (rating - *s);
        for t in topics {
            let e = self.topics.entry(t.clone()).or_insert(Topic { score: START, seen: 0 });
            e.seen += 1;
            // The first videos of a topic move its score faster.
            let step = (1.0 / (f64::from(e.seen) + 1.0)).max(LEARNING_RATE);
            e.score += step * (rating - e.score);
        }
        while self.topics.len() > MAX_TOPICS {
            let Some(k) = self.topics.iter().min_by_key(|(_, t)| t.seen).map(|(k, _)| k.clone()) else { break };
            self.topics.remove(&k);
        }
    }

    /// "Not interested": the topics drop at once.
    pub fn dislike(&mut self, topics: &[String]) {
        for t in topics {
            let e = self.topics.entry(t.clone()).or_insert(Topic { score: START, seen: 0 });
            e.seen += 5;
            e.score = 0.0;
        }
    }

    pub fn reset(&mut self) {
        self.score = Mixer::default().score;
        self.topics.clear();
    }

    /// How well a waiting video fits the user, 0 to 1; 0.5 when nothing is known.
    pub fn affinity(&self, topics: &[String]) -> f64 {
        let (mut sum, mut weight) = (0.0, 0.0);
        for t in topics.iter().filter_map(|t| self.topics.get(t)) {
            let w = f64::from(t.seen.min(5));
            sum += w * t.score;
            weight += w;
        }
        // Two unseen votes for "no opinion" keep one video from deciding.
        (sum + 2.0 * START) / (weight + 2.0)
    }

    /// Share of the feed per site, summing to 1 over `available`.
    pub fn shares(&self, available: &[Site]) -> BTreeMap<Site, f64> {
        let raw: BTreeMap<Site, f64> = available
            .iter()
            .filter(|s| self.boost[s] > 0.0)
            .map(|s| (*s, self.boost[s] * (0.05 + self.score[s] * self.score[s])))
            .collect();
        let total: f64 = raw.values().sum();
        let free = 1.0 - MIN_SHARE * raw.len() as f64;
        raw.into_iter().map(|(s, v)| (s, MIN_SHARE + free * v / total)).collect()
    }

    /// Picks one of the waiting videos and returns its place in the list. `roll` is 0..1.
    pub fn pick(&self, waiting: &[(Site, Vec<String>)], roll: f64) -> Option<usize> {
        let sites: Vec<Site> = waiting.iter().map(|w| w.0).collect();
        let mut share = self.shares(&sites);
        if self.streak >= MAX_STREAK && share.len() > 1 {
            share.retain(|s, _| Some(*s) != self.last);
        }
        let weight = |(site, topics): &(Site, Vec<String>)| {
            let same = sites.iter().filter(|s| *s == site).count() as f64;
            let again = if Some(*site) == self.last { AGAIN } else { 1.0 };
            share.get(site).map_or(0.0, |v| v / same * again * (0.25 + 1.5 * self.affinity(topics)))
        };
        let weights: Vec<f64> = waiting.iter().map(weight).collect();
        let mut left = roll * weights.iter().sum::<f64>();
        for (i, w) in weights.iter().enumerate() {
            left -= w;
            if left < 0.0 {
                return Some(i);
            }
        }
        weights.iter().rposition(|w| *w > 0.0)
    }

    /// Records that `site` is on screen, for the streak limit.
    pub fn shown(&mut self, site: Site) {
        self.streak = if self.last == Some(site) { self.streak + 1 } else { 1 };
        self.last = Some(site);
    }

    /// The tags the user likes most.
    pub fn favourites(&self, count: usize) -> Vec<String> {
        let mut v: Vec<_> = self.topics.iter().filter(|(k, t)| k.starts_with('#') && t.score > 0.55).collect();
        v.sort_by(|a, b| {
            let rank = |t: &Topic| t.score * f64::from(t.seen.min(10) + 2);
            rank(b.1).total_cmp(&rank(a.1))
        });
        v.into_iter().take(count).map(|(k, _)| k.clone()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick(m: &Mixer, w: &[(Site, Vec<String>)], roll: f64) -> Option<Site> {
        m.pick(w, roll).map(|i| w[i].0)
    }

    fn waiting(tags: [&str; 3]) -> Vec<(Site, Vec<String>)> {
        Site::ALL.iter().zip(tags).map(|(s, t)| (*s, topics_of(*s, "", t))).collect()
    }

    #[test]
    fn rating_follows_attention() {
        assert_eq!(rate(1.0, 20.0, false), 0.0);
        assert_eq!(rate(10.0, 20.0, false), 0.5);
        assert_eq!(rate(30.0, 600.0, false), 1.0);
        assert_eq!(rate(0.0, 20.0, true), 1.0);
    }

    #[test]
    fn shares_sum_to_one_and_keep_a_minimum() {
        let mut m = Mixer::default();
        for _ in 0..200 {
            m.learn(Site::Tiktok, &[], 1.0);
            m.learn(Site::Reels, &[], 0.0);
        }
        let s = m.shares(&Site::ALL);
        assert!((s.values().sum::<f64>() - 1.0).abs() < 1e-9);
        assert!(s[&Site::Tiktok] > s[&Site::Shorts] && s[&Site::Shorts] > s[&Site::Reels]);
        assert!(s[&Site::Reels] >= MIN_SHARE);
    }

    #[test]
    fn a_site_that_is_off_never_plays() {
        let mut m = Mixer::default();
        m.boost.insert(Site::Shorts, 0.0);
        for i in 0..100 {
            assert_ne!(pick(&m, &waiting(["", "", ""]), f64::from(i) / 100.0), Some(Site::Shorts));
        }
    }

    #[test]
    fn no_long_streaks() {
        let mut m = Mixer::default();
        m.shown(Site::Tiktok);
        m.shown(Site::Tiktok);
        for i in 0..100 {
            assert_ne!(pick(&m, &waiting(["", "", ""]), f64::from(i) / 100.0), Some(Site::Tiktok));
        }
        assert_eq!(pick(&m, &[(Site::Tiktok, vec![])], 0.5), Some(Site::Tiktok));
    }

    #[test]
    fn liked_tags_win_and_disliked_tags_lose() {
        let mut m = Mixer::default();
        for _ in 0..5 {
            m.learn(Site::Reels, &topics_of(Site::Reels, "", "#Cats"), 1.0);
        }
        m.dislike(&topics_of(Site::Shorts, "", "#pranks"));
        let w = waiting(["#news", "so cute #cats #fyp", "#pranks"]);
        let count = |site| (0..1000).filter(|i| pick(&m, &w, f64::from(*i) / 1000.0) == Some(site)).count();
        assert!(count(Site::Reels) > count(Site::Tiktok));
        assert!(count(Site::Tiktok) > 2 * count(Site::Shorts));
        assert_eq!(m.favourites(3), ["#cats"]);
    }

    #[test]
    fn reads_topics() {
        assert_eq!(topics_of(Site::Reels, "Ann", "a #One#two, #fyp #viral"), ["#one", "#two", "reels@ann"]);
    }
}
