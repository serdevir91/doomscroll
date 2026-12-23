//! The three video sites.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Site {
    Tiktok,
    Reels,
    Shorts,
}

impl Site {
    pub const ALL: [Site; 3] = [Site::Tiktok, Site::Reels, Site::Shorts];

    pub fn label(self) -> &'static str {
        match self {
            Site::Tiktok => "TikTok",
            Site::Reels => "Instagram",
            Site::Shorts => "YouTube",
        }
    }

    pub fn feed_url(self) -> &'static str {
        match self {
            Site::Tiktok => "https://www.tiktok.com/foryou",
            Site::Reels => "https://www.instagram.com/reels/",
            Site::Shorts => "https://m.youtube.com/shorts",
        }
    }

    pub fn login_url(self) -> &'static str {
        match self {
            Site::Tiktok => "https://www.tiktok.com/login",
            Site::Reels => "https://www.instagram.com/accounts/login/",
            Site::Shorts => {
                "https://accounts.google.com/ServiceLogin?service=youtube&continue=https%3A%2F%2Fm.youtube.com%2Fshorts"
            }
        }
    }

    /// Address of a creator's page.
    pub fn author_url(self, author: &str) -> String {
        match self {
            Site::Tiktok => format!("https://www.tiktok.com/@{author}"),
            Site::Reels => format!("https://www.instagram.com/{author}/reels/"),
            Site::Shorts => format!("https://m.youtube.com/@{author}/shorts"),
        }
    }

    /// Address that opens a saved video inside the site's own feed.
    pub fn video_url(self, url: &str) -> String {
        match self {
            Site::Shorts => url.replace("://www.", "://m."),
            Site::Reels => url.replace("/reel/", "/reels/"),
            Site::Tiktok => url.to_string(),
        }
    }

    fn domain(self) -> &'static str {
        match self {
            Site::Tiktok => "tiktok.com",
            Site::Reels => "instagram.com",
            Site::Shorts => "youtube.com",
        }
    }

    /// True for the site's home page, where a site lands after sign-in.
    pub fn is_home(self, url: &str) -> bool {
        split(url).is_some_and(|(_, host, path)| self.owns(host) && path.trim_matches('/').is_empty())
    }

    fn owns(self, host: &str) -> bool {
        host == self.domain() || host.strip_suffix(self.domain()).is_some_and(|h| h.ends_with('.'))
    }
}

fn split(url: &str) -> Option<(&str, &str, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest[..end].rsplit('@').next()?.split(':').next()?;
    let path = rest[end..].split(['?', '#']).next()?;
    Some((scheme, host, path))
}

/// Sites try to open their own apps with custom schemes, or their store page,
/// which would end the feed.
pub fn may_open(url: &str) -> bool {
    if url.starts_with("about:") || url.starts_with("blob:") {
        return true;
    }
    let Some((scheme, host, _)) = split(url) else { return false };
    matches!(scheme, "http" | "https")
        && !matches!(host, "play.google.com" | "apps.apple.com" | "itunes.apple.com")
        && !host.ends_with(".onelink.me")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_store_and_app_links() {
        assert!(may_open("https://www.tiktok.com/foryou"));
        assert!(may_open("https://accounts.google.com/x"));
        assert!(!may_open("snssdk1233://feed"));
        assert!(!may_open("intent://instagram.com/#Intent;end"));
        assert!(!may_open("https://play.google.com/store/apps/details?id=x"));
        assert!(!may_open("https://tiktok.onelink.me/a"));
    }

    #[test]
    fn knows_the_home_page() {
        assert!(Site::Reels.is_home("https://www.instagram.com/?a=1"));
        assert!(!Site::Reels.is_home("https://www.instagram.com/reels/"));
        assert!(!Site::Reels.is_home("https://notinstagram.com/"));
    }
}
