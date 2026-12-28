//! Avatar pictures from VRChat's servers, at the addresses VRCX remembers. Kept once downloaded.

use crate::store;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{fs, time::Duration};

fn ours(u: &reqwest::Url) -> bool {
    u.scheme() == "https" && u.host_str().is_some_and(|h| h.ends_with(".vrchat.cloud"))
}
/// `allowed` is asked again after each wait, as it can be switched off meanwhile.
pub async fn picture(id: String, url: String, allowed: impl Fn() -> bool) -> Option<String> {
    let name = id.strip_prefix("avtr_")?;
    if !name.chars().all(|c| c.is_ascii_hexdigit() || c == '-') || !allowed() {
        return None;
    }
    let file = store::folder().ok()?.join(format!("{id}.img"));
    let bytes = if let Ok(bytes) = fs::read(&file) {
        bytes
    } else {
        let u = reqwest::Url::parse(&url).ok()?;
        if !ours(&u) {
            return None;
        }
        static LIMIT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _lock = LIMIT.lock().await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        if !allowed() {
            return None;
        }
        let mut res = reqwest::Client::builder()
            .user_agent("V2OSC/0.2")
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::custom(|a| {
                if ours(a.url()) && a.previous().len() < 4 {
                    a.follow()
                } else {
                    a.stop()
                }
            }))
            .build()
            .ok()?
            .get(u)
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?;
        let mut b = Vec::new();
        while let Some(chunk) = res.chunk().await.ok()? {
            if b.len() + chunk.len() > 5000000 {
                return None;
            }
            b.extend_from_slice(&chunk)
        }
        if !allowed() || !(b.starts_with(b"\x89PNG") || b.starts_with(&[255, 216])) {
            return None;
        }
        store::replace(&file, &b).ok()?;
        b
    };
    let kind = if bytes.starts_with(b"\x89PNG") {
        "png"
    } else {
        "jpeg"
    };
    Some(format!(
        "data:image/{kind};base64,{}",
        STANDARD.encode(bytes)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_picture_needs_permission_and_nothing_else_is_asked_for() {
        if store::tests::elsewhere(
            "pictures::tests::a_kept_picture_needs_permission_and_nothing_else_is_asked_for",
        ) {
            return;
        }
        let ask = |id: &str, url: &str, on: bool| {
            tauri::async_runtime::block_on(picture(id.into(), url.into(), move || on))
        };
        fs::write(store::folder().unwrap().join("avtr_abc.img"), b"\x89PNG").unwrap();
        assert_eq!(ask("avtr_abc", "", false), None);
        assert_eq!(
            ask("avtr_abc", "", true).unwrap(),
            "data:image/png;base64,iVBORw=="
        );
        assert_eq!(ask("avtr_../abc", "", true), None);
        for url in [
            "",
            "http://api.vrchat.cloud/a.png",
            "https://example.com/a.png",
            "https://vrchat.cloud.example/a.png",
        ] {
            assert_eq!(ask("avtr_def", url, true), None);
        }
    }
}
