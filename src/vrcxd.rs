//! Optional read-only avatar catalogue from a VRCXD server, over its stateless MCP endpoint.
use crate::{
    Result, integration,
    speech::{origin, setting},
};
use reqwest::{Client, StatusCode, Url, header::ACCEPT, redirect::Policy};
use serde_json::{Value, json};
use std::{collections::HashSet, time::Duration};

const VERSION: &str = "2025-06-18";
const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_PAGES: usize = 25;
const MAX_AVATARS: usize = 5000;
const UNEXPECTED: &str = "VRCXD sent an unexpected reply";

/// The server and token from the environment, or None when neither is set.
fn configured() -> Result<Option<(Url, String)>> {
    let token = setting("VRCXD_TOKEN", "");
    if token.is_empty() && setting("VRCXD_URL", "").is_empty() {
        return Ok(None);
    }
    let base = origin("VRCXD")?;
    // Only a token that reads one account will do. A full server token must never leave this PC.
    if !token.starts_with("vrcxd_mcp_") || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("V2OSC_VRCXD_TOKEN must be an assistant token starting with vrcxd_mcp_".into());
    }
    Ok(Some((base, token)))
}
fn name(base: &Url) -> String {
    base.origin().ascii_serialization()
}
/// What the Permissions page shows: the server's origin, or what is wrong with the setup.
pub fn display() -> Value {
    match configured() {
        Ok(None) => json!({"origin":"","problem":""}),
        Ok(Some((base, _))) => json!({"origin":name(&base),"problem":""}),
        Err(e) => json!({"origin":"","problem":e}),
    }
}
/// The permission counts only for the server it was given for.
fn approved(base: &Url) -> bool {
    integration::profile(None).is_ok_and(|p| {
        p["settings"]["use_vrcxd"] == true && p["settings"]["vrcxdOrigin"] == name(base).as_str()
    })
}

struct Session<'a, F> {
    client: Client,
    url: Url,
    token: &'a str,
    allowed: F,
    id: u64,
}
impl<'a, F: Fn() -> bool> Session<'a, F> {
    fn new(base: &Url, token: &'a str, allowed: F) -> Result<Self> {
        let mut client = Client::builder()
            .redirect(Policy::none())
            .timeout(Duration::from_secs(10));
        if base.scheme() == "http" {
            // A proxy would carry the token off this PC in the clear.
            client = client.no_proxy();
        }
        let mut url = base.clone();
        url.set_path("/1/mcp");
        Ok(Self {
            client: client.build().map_err(|_| "Cannot start a connection")?,
            url,
            token,
            allowed,
            id: 0,
        })
    }
    // Errors are fixed texts, so they can hold neither the token nor what the server sent.
    async fn post(&self, body: &Value) -> Result<Vec<u8>> {
        if !(self.allowed)() {
            return Err("Allow VRCXD on the Permissions page first".into());
        }
        let mut request = self
            .client
            .post(self.url.clone())
            .bearer_auth(self.token)
            .header(ACCEPT, "application/json, text/event-stream")
            .json(body);
        if body["method"] != "initialize" {
            request = request.header("MCP-Protocol-Version", VERSION);
        }
        let mut reply = request.send().await.map_err(|_| "VRCXD did not answer")?;
        match reply.status() {
            StatusCode::UNAUTHORIZED => {
                return Err("VRCXD refused the token. It may have expired or been revoked.".into());
            }
            StatusCode::NOT_FOUND => return Err("MCP is switched off on the VRCXD server".into()),
            s if !s.is_success() => {
                return Err(format!("VRCXD answered with status {}", s.as_u16()));
            }
            _ => {}
        }
        let mut out = vec![];
        while let Some(chunk) = reply.chunk().await.map_err(|_| "VRCXD stopped answering")? {
            if out.len() + chunk.len() > MAX_BYTES {
                return Err("VRCXD sent too much data".into());
            }
            out.extend_from_slice(&chunk);
        }
        Ok(out)
    }
    async fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.id += 1;
        let body = json!({"jsonrpc":"2.0","id":self.id,"method":method,"params":params});
        answer(&self.post(&body).await?, self.id)
    }
    async fn avatars(&mut self) -> Result<Value> {
        let hello = self
            .call(
                "initialize",
                json!({"protocolVersion":VERSION,"capabilities":{},"clientInfo":{"name":"v2osc","version":env!("CARGO_PKG_VERSION")}}),
            )
            .await?;
        if hello["protocolVersion"] != VERSION || !hello["capabilities"]["tools"].is_object() {
            return Err(UNEXPECTED.into());
        }
        self.post(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
            .await?;
        let (mut avatars, mut seen) = (vec![], HashSet::new());
        let (mut current, mut offset) = (Value::Null, 0);
        for _ in 0..MAX_PAGES {
            let reply = self
                .call(
                    "tools/call",
                    json!({"name":"get_my_avatars","arguments":{"limit":200,"offset":offset}}),
                )
                .await?;
            let data = structured(reply).ok_or(UNEXPECTED)?;
            if offset == 0 {
                current = avatar(&data["current"]).unwrap_or_default();
            }
            let page = &data["avatars"];
            for item in page["items"].as_array().ok_or(UNEXPECTED)? {
                if avatars.len() < MAX_AVATARS
                    && let Some(row) = avatar(item)
                    && seen.insert(row["id"].to_string())
                {
                    avatars.push(row);
                }
            }
            match &page["nextOffset"] {
                Value::Null => break,
                next => {
                    offset = next.as_u64().filter(|n| *n > offset).ok_or(UNEXPECTED)?;
                }
            }
            if avatars.len() == MAX_AVATARS {
                break;
            }
        }
        Ok(json!({"avatars":avatars,"current":current}))
    }
}
/// The result of one request, from a plain JSON reply or from the events of a stream.
fn answer(raw: &[u8], id: u64) -> Result<Value> {
    let text = std::str::from_utf8(raw).map_err(|_| UNEXPECTED)?;
    let mut messages = vec![];
    if text.trim_start().starts_with('{') {
        messages.push(text.to_owned());
    } else {
        let mut data: Vec<&str> = vec![];
        for line in text.lines().chain([""]) {
            if let Some(part) = line.strip_prefix("data:") {
                data.push(part.strip_prefix(' ').unwrap_or(part));
            } else if line.is_empty() && !data.is_empty() {
                messages.push(data.join("\n"));
                data.clear();
            }
        }
    }
    for message in messages {
        let mut message: Value = serde_json::from_str(&message).map_err(|_| UNEXPECTED)?;
        if message["id"] != id {
            continue;
        }
        let result = message["result"].take();
        if !result.is_object() || result["isError"] == true {
            return Err("VRCXD could not list the avatars".into());
        }
        return Ok(result);
    }
    Err(UNEXPECTED.into())
}
fn structured(mut reply: Value) -> Option<Value> {
    let data = reply["structuredContent"].take();
    if data.is_object() {
        return Some(data);
    }
    serde_json::from_str(reply["content"][0]["text"].as_str()?).ok()
}
/// Other players write these names, so they are cut short and lose their control characters.
fn text(value: &Value, max: usize) -> String {
    let s = value.as_str().unwrap_or_default();
    let s: String = s.chars().filter(|c| !c.is_control()).take(max).collect();
    s.trim().into()
}
fn avatar(row: &Value) -> Option<Value> {
    let id = row["avatarId"].as_str()?;
    let suffix = id.strip_prefix("avtr_")?;
    if suffix.is_empty()
        || suffix.len() > 64
        || !suffix.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
    {
        return None;
    }
    let sources: Vec<_> = ["current", "own", "recent", "favorite", "local_favorite"]
        .into_iter()
        .filter(|s| {
            row["sources"]
                .as_array()
                .is_some_and(|a| a.iter().any(|v| v == s))
        })
        .collect();
    Some(json!({
        "id": id,
        "name": text(&row["name"], 100),
        "author": text(&row["authorName"], 100),
        "own": row["isOwn"] == true,
        "sources": sources,
        "lastWorn": text(&row["lastWornAt"], 40),
    }))
}
#[tauri::command]
pub async fn vrcxd_avatars() -> Result<Value> {
    let (base, token) = configured()?.ok_or("VRCXD is not set up")?;
    let mut session = Session::new(&base, &token, || approved(&base))?;
    tokio::time::timeout(Duration::from_secs(60), session.avatars())
        .await
        .map_err(|_| "VRCXD took too long")?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, thread};
    use tiny_http::{Header, Response, Server};
    const TOKEN: &str = "vrcxd_mcp_local-test";
    const EMPTY: &str = r#"{"avatars":{"items":[]}}"#;

    fn server() -> (Server, Url) {
        let server = Server::http("127.0.0.1:0").unwrap();
        let url = Url::parse(&format!("http://{}", server.server_addr())).unwrap();
        (server, url)
    }
    fn reply(status: u16, body: impl Into<Vec<u8>>) -> Response<std::io::Cursor<Vec<u8>>> {
        Response::from_data(body).with_status_code(status)
    }
    fn result(body: &Value, result: Value) -> Vec<u8> {
        json!({"jsonrpc":"2.0","id":body["id"],"result":result})
            .to_string()
            .into_bytes()
    }
    fn structured(data: &str) -> Value {
        json!({"content":[],"structuredContent":serde_json::from_str::<Value>(data).unwrap()})
    }
    /// Answers the handshake, and `tool` answers each tool call. Returns the tool arguments.
    fn serve(
        server: Server,
        tool: impl Fn(usize, &Value) -> Response<std::io::Cursor<Vec<u8>>> + Send + 'static,
    ) -> thread::JoinHandle<Vec<Value>> {
        thread::spawn(move || {
            let (mut calls, mut methods) = (vec![], vec![]);
            // Ends once the client has gone quiet.
            while let Some(mut r) = server.recv_timeout(Duration::from_millis(1500)).unwrap() {
                assert_eq!((r.method().as_str(), r.url()), ("POST", "/1/mcp"));
                let header = |name: &'static str| {
                    let found = r.headers().iter().find(|h| h.field.equiv(name));
                    found.map(|h| h.value.to_string())
                };
                assert_eq!(header("authorization"), Some(format!("Bearer {TOKEN}")));
                assert!(header("accept").unwrap().contains("text/event-stream"));
                let version = header("mcp-protocol-version");
                let mut raw = String::new();
                r.as_reader().read_to_string(&mut raw).unwrap();
                let body: Value = serde_json::from_str(&raw).unwrap();
                let method = body["method"].as_str().unwrap().to_owned();
                assert_eq!(version.is_none(), method == "initialize");
                let answer = match method.as_str() {
                    "initialize" => reply(
                        200,
                        result(
                            &body,
                            json!({"protocolVersion":VERSION,"capabilities":{"tools":{}}}),
                        ),
                    ),
                    "notifications/initialized" => reply(202, ""),
                    _ => {
                        assert_eq!(body["params"]["name"], "get_my_avatars");
                        calls.push(body["params"]["arguments"].clone());
                        tool(calls.len() - 1, &body)
                    }
                };
                methods.push(method);
                r.respond(answer).unwrap();
            }
            assert_eq!(methods[..2], ["initialize", "notifications/initialized"]);
            calls
        })
    }
    fn read(url: &Url) -> Result<Value> {
        let out = tauri::async_runtime::block_on(async {
            Session::new(url, TOKEN, || true)?.avatars().await
        });
        if let Err(e) = &out {
            assert!(!e.contains(TOKEN) && !e.contains("secret-body"), "{e}");
        }
        out
    }

    #[test]
    fn pages_in_json_and_events() {
        let (server, url) = server();
        let calls = serve(server, |n, body| {
            if n == 0 {
                let page = r#"{"account":{"id":"usr_a","displayName":"A"},
                    "current":{"avatarId":"avtr_a1","name":"Fox","isOwn":true,"isCurrent":true,"sources":["current","own"]},
                    "avatars":{"items":[
                        {"avatarId":"avtr_a1","name":"Fox","isOwn":true,"isCurrent":true,"sources":["current","own"]},
                        {"avatarId":"avtr_../x","name":"Bad"},{"name":"No id"},7],
                    "offset":0,"truncated":true,"nextOffset":200},"caveats":[]}"#;
                return reply(200, result(body, structured(page)));
            }
            let long = "W\u{7}".repeat(300);
            let page = json!({"current":null,"avatars":{"items":[
                {"avatarId":"avtr_a1","name":"Again"},
                {"avatarId":"avtr_b2","name":long,"authorName":"Maker","isOwn":false,"sources":["recent","favorite","<b>"],"lastWornAt":"2026-12-01T10:00:00+00:00"}
            ],"nextOffset":null}});
            let other = r#"{"jsonrpc":"2.0","method":"notifications/message","params":{}}"#;
            // Without structuredContent, the same answer is in the text.
            let body = result(
                body,
                json!({"content":[{"type":"text","text":page.to_string()}]}),
            );
            let body = String::from_utf8(body).unwrap();
            reply(
                200,
                format!(": hello\r\ndata: {other}\r\n\r\nevent: message\r\ndata: {body}\r\n\r\n"),
            )
            .with_header("Content-Type: text/event-stream".parse::<Header>().unwrap())
        });
        let data = read(&url).unwrap();
        let fox = json!({"id":"avtr_a1","name":"Fox","author":"","own":true,"sources":["current","own"],"lastWorn":""});
        assert_eq!(data["current"], fox);
        assert_eq!(
            data["avatars"],
            json!([fox, {"id":"avtr_b2","name":"W".repeat(100),"author":"Maker","own":false,"sources":["recent","favorite"],"lastWorn":"2026-12-01T10:00:00+00:00"}])
        );
        assert_eq!(
            calls.join().unwrap(),
            [
                json!({"limit":200,"offset":0}),
                json!({"limit":200,"offset":200})
            ]
        );
    }
    #[test]
    fn paging_ends() {
        let (stuck, url) = server();
        let calls = serve(stuck, |_, body| {
            reply(
                200,
                result(
                    body,
                    structured(r#"{"avatars":{"items":[],"nextOffset":200}}"#),
                ),
            )
        });
        assert_eq!(read(&url).unwrap_err(), UNEXPECTED);
        assert_eq!(calls.join().unwrap().len(), 2);

        let (endless, url) = server();
        let calls = serve(endless, |n, body| {
            let page = json!({"avatars":{"items":[],"nextOffset":n + 1}}).to_string();
            reply(200, result(body, structured(&page)))
        });
        read(&url).unwrap();
        assert_eq!(calls.join().unwrap().len(), MAX_PAGES);
    }
    #[test]
    fn refusals() {
        type Answer = fn(usize, &Value) -> Response<std::io::Cursor<Vec<u8>>>;
        let cases: [(Answer, &str); 7] = [
            (|_, _| reply(401, "secret-body"), "refused the token"),
            (|_, _| reply(500, "secret-body"), "status 500"),
            (|_, _| reply(404, "secret-body"), "switched off"),
            (|_, _| reply(200, "secret-body"), UNEXPECTED),
            (
                |_, _| reply(200, vec![b' '; MAX_BYTES + 1]),
                "too much data",
            ),
            (
                |_, body| {
                    let failed =
                        json!({"isError":true,"content":[{"type":"text","text":"secret-body"}]});
                    reply(200, result(body, failed))
                },
                "could not list",
            ),
            (
                |_, body| {
                    let error = json!({"jsonrpc":"2.0","id":body["id"],"error":{"code":1,"message":"secret-body"}});
                    reply(200, error.to_string())
                },
                "could not list",
            ),
        ];
        for (tool, expected) in cases {
            let (server, url) = server();
            let calls = serve(server, tool);
            let error = read(&url).unwrap_err();
            assert!(error.contains(expected), "{error}");
            assert_eq!(calls.join().unwrap().len(), 1);
        }
    }
    #[test]
    fn redirects_are_not_followed() {
        let ((elsewhere, target), (server, url)) = (server(), server());
        let calls = serve(server, move |_, _| {
            let to = format!("Location: {target}1/mcp")
                .parse::<Header>()
                .unwrap();
            reply(307, "").with_header(to)
        });
        assert!(read(&url).unwrap_err().contains("status 307"));
        assert_eq!(calls.join().unwrap().len(), 1);
        assert!(elsewhere.try_recv().unwrap().is_none());
    }
    #[test]
    fn needs_a_scoped_token_and_the_permission() {
        // The child has its own environment and profile, as in speech.rs.
        if let Ok(case) = env::var("V2OSC_VRCXD_CHILD") {
            let on =
                json!({"use_vrcxd":true,"vrcxdOrigin":env::var("V2OSC_VRCXD_ORIGIN").unwrap()});
            let settings = match case.as_str() {
                "off" => json!({"use_vrcxd":false,"vrcxdOrigin":on["vrcxdOrigin"]}),
                "moved" => json!({"use_vrcxd":true,"vrcxdOrigin":"https://example.com"}),
                _ => on,
            };
            integration::profile(Some(json!({"settings":settings}))).unwrap();
            let out = tauri::async_runtime::block_on(vrcxd_avatars());
            let shown = format!("{} {out:?}", display());
            assert!(!shown.contains("local-test"));
            match case.as_str() {
                "ok" => assert_eq!(out.unwrap()["avatars"], json!([])),
                "off" | "moved" => assert!(out.unwrap_err().contains("Permissions")),
                "full" => assert!(out.unwrap_err().contains("vrcxd_mcp_")),
                _ => assert!(out.unwrap_err().contains("HTTPS")),
            }
            return;
        }
        for case in ["ok", "off", "moved", "full", "http"] {
            let (server, url) = server();
            let dir = tempfile::tempdir().unwrap();
            let run = || {
                let status = std::process::Command::new(env::current_exe().unwrap())
                    .args([
                        "--exact",
                        "vrcxd::tests::needs_a_scoped_token_and_the_permission",
                    ])
                    .env("V2OSC_VRCXD_CHILD", case)
                    .env("V2OSC_VRCXD_ORIGIN", name(&url))
                    .env("LOCALAPPDATA", dir.path())
                    .env(
                        "V2OSC_VRCXD_URL",
                        if case == "http" {
                            "http://192.0.2.1".into()
                        } else {
                            url.to_string()
                        },
                    )
                    .env(
                        "V2OSC_VRCXD_TOKEN",
                        if case == "full" { "local-test" } else { TOKEN },
                    )
                    .status()
                    .unwrap();
                assert!(status.success(), "{case}");
            };
            if case == "ok" {
                let calls = serve(server, |_, body| {
                    reply(200, result(body, structured(EMPTY)))
                });
                run();
                assert_eq!(calls.join().unwrap().len(), 1);
            } else {
                run();
                assert!(server.try_recv().unwrap().is_none(), "{case}");
            }
        }
    }
}
