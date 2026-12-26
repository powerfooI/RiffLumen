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
    if release["draft"].as_bool() == Some(true) || release["prerelease"].as_bool() == Some(true) {
        return Err("Expected a published stable release".into());
    }
    let tag = release["tag_name"]
        .as_str()
        .and_then(|v| v.strip_prefix('v'))
        .ok_or("Invalid release tag")?;
    let asset = format!("RiffLumen-{tag}-macOS-arm64.dmg");
    let found = release["assets"]
        .as_array()
        .is_some_and(|list| list.iter().any(|v| v["name"] == asset));
    offer(tag, found.then_some(asset), current, prerelease)
}

fn offer(
    tag: &str,
    asset: Option<String>,
    current: [u32; 3],
    prerelease: bool,
) -> Result<(String, Option<String>)> {
    let latest = version(tag).ok_or("Invalid version")?;
    let link = (latest > current || (prerelease && latest == current)).then(|| {
        if let Some(asset) = asset {
            format!("https://github.com/{REPO}/releases/download/v{tag}/{asset}")
        } else {
            format!("https://github.com/{REPO}/releases/tag/v{tag}")
        }
    });
    Ok((tag.to_owned(), link))
}
// An unauthenticated API request can hit a shared rate limit. Inspect the
// official latest release redirect without following it or using credentials.
fn stable_redirect(body: &str) -> Result<Option<(String, Option<String>)>> {
    let location = body
        .strip_prefix("302 ")
        .ok_or("Unexpected release response")?;
    let base = format!("https://github.com/{REPO}/releases");
    if location == base {
        return Ok(None);
    }
    let tag = location
        .strip_prefix(&format!("{base}/tag/v"))
        .ok_or("Unexpected release redirect")?;
    offer(
        tag,
        None,
        version(CURRENT).ok_or("Invalid app version")?,
        !env!("CARGO_PKG_VERSION_PRE").is_empty(),
    )
    .map(Some)
}

fn release_page() -> Result<Option<(String, Option<String>)>> {
    let output = Process::new("/usr/bin/curl")
        .args([
            "-q",
            "-sS",
            "-I",
            "--max-time",
            "8",
            "-o",
            "/dev/null",
            "-w",
            "%{http_code} %{redirect_url}",
            "-A",
            "RiffLumen",
            &format!("https://github.com/{REPO}/releases/latest"),
        ])
        .output()?;
    if !output.status.success() {
        return Err("Release service unavailable".into());
    }
    stable_redirect(std::str::from_utf8(&output.stdout)?)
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
        (_, b"403" | b"429") => release_page(),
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
                    None => r.text("No stable release yet", "尚无正式版").into(),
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
    fn preview_upgrade_requires_a_published_stable_release() {
        let stable =
            br#"{"tag_name":"v0.4.0","assets":[{"name":"RiffLumen-0.4.0-macOS-arm64.dmg"}]}"#;
        let (_, url) = parse_for(stable, [0, 4, 0], true).unwrap();
        assert!(url
            .unwrap()
            .ends_with("/v0.4.0/RiffLumen-0.4.0-macOS-arm64.dmg"));
        assert!(parse_for(stable, [0, 4, 0], false).unwrap().1.is_none());
        assert!(parse(br#"{"tag_name":"v1.0.0","draft":true}"#).is_err());
        assert!(parse(br#"{"tag_name":"v1.0.0","prerelease":true}"#).is_err());
    }
    #[test]
    fn rate_limit_fallback_only_accepts_the_official_stable_tag_or_release_index() {
        let base = format!("302 https://github.com/{REPO}/releases");
        assert!(stable_redirect(&base).unwrap().is_none());
        let release = stable_redirect(&format!("{base}/tag/v2.0.0"))
            .unwrap()
            .unwrap();
        assert_eq!(
            release.1.unwrap(),
            format!("https://github.com/{REPO}/releases/tag/v2.0.0")
        );
        for suffix in [
            "/tag/v2.0.0-pre.1",
            "/tag/v02.0.0",
            "/tag/v2.0.0/other",
            "?next=x",
        ] {
            assert!(stable_redirect(&format!("{base}{suffix}")).is_err());
        }
        assert!(stable_redirect("302 https://example.org/releases/tag/v2.0.0").is_err());
        assert!(stable_redirect("403 ").is_err());
    }

    #[test]
    #[ignore = "queries the official public GitHub release service"]
    fn public_update_check() -> Result<()> {
        println!("Latest stable: {:?}", latest()?);
        println!("Release page: {:?}", release_page()?);
        Ok(())
    }

    #[test]
    fn only_open_known_assets_under_the_official_repo() {
        let (_,link)=parse(br#"{"tag_name":"v0.10.0","assets":[{"name":"RiffLumen-0.10.0-macOS-arm64.dmg","browser_download_url":"file:///bad"}]}"#).unwrap();
        assert_eq!(link.unwrap(),"https://github.com/powerfooI/RiffLumen/releases/download/v0.10.0/RiffLumen-0.10.0-macOS-arm64.dmg");
        assert!(parse(br#"{"tag_name":"v0.1.0"}"#).unwrap().1.is_none());
        assert!(parse(br#"{"tag_name":"v9.0.1/../bad"}"#).is_err());
    }
}
