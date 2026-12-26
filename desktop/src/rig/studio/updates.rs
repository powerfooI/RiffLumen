//! A user-initiated public release check. Never execute an artifact, or open
//! a URL supplied by release metadata.
use super::*;
const REPO: &str = "powerfooI/RiffLumen";
// Cargo validates the local version. Remote tags stay strictly vMAJOR.MINOR.PATCH.
const CURRENT: &str = concat!(
    env!("CARGO_PKG_VERSION_MAJOR"),
    ".",
    env!("CARGO_PKG_VERSION_MINOR"),
    ".",
    env!("CARGO_PKG_VERSION_PATCH"),
);
fn version(input: &str) -> Option<[u32; 3]> {
    let mut numbers = input.split('.');
    let mut parts = [0; 3];
    for part in &mut parts {
        let text = numbers.next()?;
        *part = text.parse().ok()?;
        if part.to_string() != text {
            return None;
        }
    }
    numbers.next().is_none().then_some(parts)
}
fn parse(bytes: &[u8]) -> Result<(String, Option<String>)> {
    parse_for(
        bytes,
        version(CURRENT).ok_or("Invalid app version")?,
        !env!("CARGO_PKG_VERSION_PRE").is_empty(),
    )
}
fn parse_for(
    bytes: &[u8],
    current: [u32; 3],
    prerelease: bool,
) -> Result<(String, Option<String>)> {
    let release: serde_json::Value = serde_json::from_slice(bytes)?;
    let tag = release["tag_name"]
        .as_str()
        .and_then(|v| v.strip_prefix('v'))
        .ok_or("Invalid release tag")?;
    let latest = version(tag).ok_or("Invalid version")?;
    let asset = format!("RiffLumen-{tag}-macOS-arm64.dmg");
    let found = release["assets"]
        .as_array()
        .is_some_and(|list| list.iter().any(|v| v["name"] == asset));
    let link = (latest > current || (prerelease && latest == current)).then(|| {
        if found {
            format!("https://github.com/{REPO}/releases/download/v{tag}/{asset}")
        } else {
            format!("https://github.com/{REPO}/releases/tag/v{tag}")
        }
    });
    Ok((tag.to_owned(), link))
}
fn latest() -> Result<Option<(String, Option<String>)>> {
    let output = Process::new("/usr/bin/curl")
        .args([
            "-q",
            "-sS",
            "--max-time",
            "12",
            "--max-filesize",
            "1048576",
            "-w",
            "%{http_code}",
            "-A",
            "RiffLumen",
            &format!("https://api.github.com/repos/{REPO}/releases/latest"),
        ])
        .output()?;
    let body = &output.stdout;
    if !output.status.success() || body.len() < 3 {
        return Err("Release check failed".into());
    }
    match body.split_at(body.len() - 3) {
        (_, b"404") => Ok(None),
        (data, b"200") => parse(data).map(Some),
        _ => Err("Release service unavailable".into()),
    }
}
impl Rig {
    pub(super) fn check_updates(&mut self) -> Result<()> {
        self.hub.update.clear();
        self.hub.download = None;
        self.prepare(
            |_| latest(),
            |r, result| {
                r.hub.update = match result {
                    None => r.text("No public releases yet", "尚无公开版本").into(),
                    Some((v, Some(link))) => {
                        r.hub.download = Some(link);
                        format!("{} v{v}", r.text("Available", "有更新"))
                    }
                    Some(_) => r.text("Up to date", "已是最新版本").into(),
                };
                Ok(())
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_release_supersedes_its_preview_but_not_the_same_stable_build() {
        let stable = br#"{"tag_name":"v0.7.0"}"#;
        assert!(parse_for(stable, [0, 7, 0], true).unwrap().1.is_some());
        assert!(parse_for(stable, [0, 7, 0], false).unwrap().1.is_none());
        assert!(parse_for(stable, [0, 8, 0], true).unwrap().1.is_none());
        assert!(parse(br#"{"tag_name":"v0.7.0-dev"}"#).is_err());
    }
    #[test]
    fn only_open_known_assets_under_the_official_repo() {
        let (_,link)=parse(br#"{"tag_name":"v0.10.0","assets":[{"name":"RiffLumen-0.10.0-macOS-arm64.dmg","browser_download_url":"file:///bad"}]}"#).unwrap();
        assert_eq!(link.unwrap(),"https://github.com/powerfooI/RiffLumen/releases/download/v0.10.0/RiffLumen-0.10.0-macOS-arm64.dmg");
        assert!(parse(br#"{"tag_name":"v0.1.0"}"#).unwrap().1.is_none());
        assert!(parse(br#"{"tag_name":"v9.0.1/../bad"}"#).is_err());
    }
}
