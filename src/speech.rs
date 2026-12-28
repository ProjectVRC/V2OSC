use crate::Result;
use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::{
    Client, Url,
    multipart::{Form, Part},
};
use serde_json::{Value, json};
use std::{env, time::Duration};

pub fn setting(key: &str, default: &str) -> String {
    env::var(format!("V2OSC_{key}")).unwrap_or_else(|_| default.into())
}
/// The server set in V2OSC_<key>_URL. Tokens go there, so plain HTTP must stay on this PC.
pub fn origin(key: &str) -> Result<Url> {
    let url = setting(&format!("{key}_URL"), "");
    let base = Url::parse(&url).map_err(|_| format!("Set V2OSC_{key}_URL to a server origin"))?;
    if base.scheme() != "https"
        && !(base.scheme() == "http"
            && matches!(base.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")))
    {
        return Err(format!("Use HTTPS or loopback HTTP for V2OSC_{key}_URL"));
    }
    if base.path() != "/"
        || base.query().is_some()
        || base.fragment().is_some()
        || !base.username().is_empty()
        || base.password().is_some()
    {
        return Err("Expected a server origin without a path or credentials".into());
    }
    Ok(base)
}
fn endpoint(speech: bool) -> Result<(Url, bool, String)> {
    let key = if speech { "TTS" } else { "STT" };
    let mut base = origin(key)?;
    let worker = match setting(&format!("{key}_API"), "openai").as_str() {
        "vrcxd" => true,
        "openai" => false,
        _ => return Err(format!("Invalid V2OSC_{key}_API")),
    };
    base.set_path(match (speech, worker) {
        (true, true) => "/v1/speak",
        (false, true) => "/v1/rehearse",
        (true, false) => "/v1/audio/speech",
        (false, false) => "/v1/audio/transcriptions",
    });
    Ok((base, worker, setting(&format!("{key}_TOKEN"), "")))
}
/// Whether text-to-speech is set up, or speech-to-text.
pub fn available(speech: bool) -> bool {
    endpoint(speech).is_ok()
}
pub fn settings() -> Value {
    let display = |tts| {
        endpoint(tts)
            .map(|(u, _, _)| u.to_string())
            .unwrap_or_default()
    };
    json!({"stt":display(false),"tts":display(true),"localWhisper":crate::whisper::available(),"vrcxd":crate::vrcxd::display()})
}
fn request(url: Url, token: String) -> Result<reqwest::RequestBuilder> {
    let mut client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30));
    if url.scheme() == "http" {
        // A proxy would carry your voice and the token off this PC in the clear.
        client = client.no_proxy();
    }
    let client = client.build().map_err(|e| e.to_string())?;
    let req = client.post(url);
    Ok(if token.is_empty() {
        req
    } else {
        req.bearer_auth(token)
    })
}
async fn fetch(req: reqwest::RequestBuilder, max: usize) -> Result<Vec<u8>> {
    let mut response = req
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let mut out = vec![];
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        if out.len() + chunk.len() > max {
            return Err("Speech response too large".into());
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}
fn wav(pcm: &[u8]) -> Vec<u8> {
    let n = pcm.len() as u32;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + n).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1, 0, 1, 0]);
    out.extend(16000u32.to_le_bytes());
    out.extend(32000u32.to_le_bytes());
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend(n.to_le_bytes());
    out.extend(pcm);
    out
}
pub async fn transcribe(audio: &[i16]) -> Result<String> {
    if audio.is_empty() || audio.len() > 128000 {
        return Err("Expected up to 8 seconds of audio".into());
    }
    let pcm: Vec<u8> = audio.iter().flat_map(|s| s.to_le_bytes()).collect();
    let (url, worker, token) = endpoint(false)?;
    let req = request(url, token)?;
    let req = if worker {
        req.json(&json!({"audio":STANDARD.encode(pcm),"language":"en"}))
    } else {
        let file = Part::bytes(wav(&pcm))
            .file_name("clip.wav")
            .mime_str("audio/wav")
            .unwrap();
        req.multipart(Form::new().part("file", file).text("language", "en").text(
            "model",
            setting("STT_MODEL", "Systran/faster-whisper-base.en"),
        ))
    };
    let body: Value = serde_json::from_slice(&fetch(req, 65536).await?)
        .map_err(|_| "Invalid transcript response")?;
    let key = if worker { "transcript" } else { "text" };
    match body.get(key) {
        Some(Value::String(s)) => Ok(s.trim().into()),
        Some(Value::Null) => Ok(String::new()),
        _ => Err("Missing transcript".into()),
    }
}
/// 24 kHz mono, 16 bits.
pub async fn speak(text: &str) -> Result<Vec<u8>> {
    if text.is_empty() || text.chars().count() > 360 {
        return Err("Invalid speech length".into());
    }
    let (url, worker, token) = endpoint(true)?;
    let body = if worker {
        json!({"voice":"af_heart","text":text})
    } else {
        json!({"voice":"af_heart","input":text,"model":setting("TTS_MODEL","speaches-ai/Kokoro-82M-v1.0-ONNX"),"response_format":"pcm"})
    };
    let pcm = fetch(request(url, token)?.json(&body), 24000 * 2 * 35).await?;
    if pcm.is_empty() || pcm.len() % 2 != 0 || pcm.starts_with(b"RIFF") {
        return Err("Expected raw 24 kHz mono PCM".into());
    }
    Ok(pcm)
}
#[test]
fn wav_format() {
    let w = wav(&[1, 2, 3, 4]);
    assert_eq!(&w[..4], b"RIFF");
    assert_eq!(&w[24..28], &16000u32.to_le_bytes());
    assert_eq!(&w[40..], &[4, 0, 0, 0, 1, 2, 3, 4]);
}
#[cfg(test)]
mod tests {
    use super::*;
    use tiny_http::{Response, Server};
    #[test]
    fn rest_contracts() {
        // Run the client in a child test process so the two configurations
        // never mutate environment variables shared with other tests.
        if env::var_os("V2OSC_MOCK_CHILD").is_some() {
            tauri::async_runtime::block_on(async {
                assert_eq!(transcribe(&[1, 2]).await.unwrap(), "hat");
                assert_eq!(speak("hat").await.unwrap(), [1, 2]);
            });
            return;
        }
        for api in ["vrcxd", "openai"] {
            let server = Server::http("127.0.0.1:0").unwrap();
            let origin = format!("http://{}", server.server_addr());
            let mut child = std::process::Command::new(env::current_exe().unwrap());
            child
                .args(["--exact", "speech::tests::rest_contracts"])
                .env("V2OSC_MOCK_CHILD", "1")
                // Nothing listens here, so a request that goes to the proxy never arrives.
                .env("HTTP_PROXY", "http://127.0.0.1:9")
                .env_remove("ALL_PROXY")
                .env_remove("NO_PROXY");
            for key in ["STT", "TTS"] {
                child
                    .env(format!("V2OSC_{key}_API"), api)
                    .env(format!("V2OSC_{key}_URL"), &origin)
                    .env(format!("V2OSC_{key}_TOKEN"), "local-test");
            }
            let mut child = child.spawn().unwrap();
            let worker = api == "vrcxd";
            for tts in [false, true] {
                let mut r = server
                    .recv_timeout(Duration::from_secs(6))
                    .unwrap()
                    .expect("missing request");
                assert!(
                    r.headers().iter().any(|h| h.field.equiv("authorization")
                        && h.value.as_str() == "Bearer local-test")
                );
                let mut data = vec![];
                r.as_reader().read_to_end(&mut data).unwrap();
                let body = String::from_utf8_lossy(&data);
                if tts {
                    assert_eq!(
                        r.url(),
                        if worker {
                            "/v1/speak"
                        } else {
                            "/v1/audio/speech"
                        }
                    );
                    assert!(body.contains("af_heart"));
                    r.respond(Response::from_data(vec![1, 2])).unwrap();
                } else if worker {
                    assert_eq!(r.url(), "/v1/rehearse");
                    assert!(body.contains("AQACAA=="));
                    r.respond(Response::from_string(r#"{"transcript":"hat"}"#))
                        .unwrap();
                } else {
                    assert_eq!(r.url(), "/v1/audio/transcriptions");
                    assert!(body.contains("RIFF") && body.contains("clip.wav"));
                    r.respond(Response::from_string(r#"{"text":"hat"}"#))
                        .unwrap();
                }
            }
            assert!(child.wait().unwrap().success());
        }
    }
}
