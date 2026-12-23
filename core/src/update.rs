//! Finds a newer version among the GitHub releases.

use serde::{Deserialize, Serialize};

pub const LATEST: &str = "https://api.github.com/repos/serdevir91/doomscroll/releases/latest";

#[derive(Debug, PartialEq, Serialize)]
pub struct Update {
    pub version: String,
    pub page: String,
    pub apk: String,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

fn parts(v: &str) -> Vec<u32> {
    let v = v.trim_start_matches('v').split('-').next().unwrap_or("");
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

fn newer(a: &str, b: &str) -> bool {
    let (mut a, mut b) = (parts(a), parts(b));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

/// The update for this phone, or None. `abis` is in the phone's order of preference.
pub fn find(release: &str, current: &str, abis: &[String]) -> Result<Option<Update>, String> {
    let r: Release = serde_json::from_str(release).map_err(|e| e.to_string())?;
    if !newer(&r.tag_name, current) {
        return Ok(None);
    }
    let apk = abis.iter().find_map(|abi| {
        let end = format!("-{abi}.apk");
        r.assets.iter().find(|a| a.name.ends_with(&end)).map(|a| a.browser_download_url.clone())
    });
    Ok(Some(Update {
        version: r.tag_name.trim_start_matches('v').to_string(),
        page: r.html_url,
        apk: apk.unwrap_or_default(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASE: &str = r#"{"tag_name":"v0.10.0","html_url":"p","assets":[
        {"name":"doomscroll-0.10.0-arm64-v8a.apk","browser_download_url":"a64"},
        {"name":"doomscroll-0.10.0-x86_64.apk","browser_download_url":"x64"}]}"#;

    #[test]
    fn picks_the_build_for_the_phone() {
        let abis = ["arm64-v8a".to_string(), "armeabi-v7a".to_string()];
        assert_eq!(find(RELEASE, "0.9.3", &abis).unwrap().unwrap().apk, "a64");
        assert_eq!(find(RELEASE, "0.10.0", &abis).unwrap(), None);
        assert_eq!(find(RELEASE, "0.11.0", &abis).unwrap(), None);
        assert_eq!(find(RELEASE, "0.2.0", &["riscv64".to_string()]).unwrap().unwrap().apk, "");
        assert!(find("<html>", "0.1.0", &abis).is_err());
    }
}
