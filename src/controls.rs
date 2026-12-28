use super::*;

#[derive(Deserialize, Serialize, Clone)]
pub struct Change {
    index: usize,
    address: String,
    value: Value,
    #[serde(default)]
    expected: Option<Value>,
}

#[derive(Clone)]
pub struct Watch {
    started: std::time::Instant,
    remaining: HashMap<String, usize>,
}
impl Watch {
    pub fn take(&mut self, address: &str, previous: &Value) -> Option<Change> {
        if self.started.elapsed().as_millis() > 500 {
            return None;
        }
        Some(Change {
            index: self.remaining.remove(address)?,
            address: address.into(),
            value: previous.clone(),
            expected: None,
        })
    }
}
fn encode(addr: &str, arg: OscType) -> Result<Vec<u8>> {
    rosc::encoder::encode(&OscPacket::Message(OscMessage {
        addr: addr.to_owned(),
        args: vec![arg],
    }))
    .map_err(|e| e.to_string())
}
fn prepare(a: &Avatar, live: &Live, changes: &[Change]) -> Result<Vec<(Change, Vec<u8>)>> {
    if live.avatar != a.id {
        return Err("Wear this avatar first".into());
    }
    let mut seen = std::collections::HashSet::new();
    let mut packets = vec![];
    for change in changes {
        let input = &a.controls.get(change.index).ok_or("Missing control")?.input;
        if change.address != input.address {
            return Err("Avatar file changed. Reopen the editor.".into());
        }
        if !seen.insert(&input.address) {
            return Err("Duplicate destination".into());
        }
        let arg = typed(&input.kind, change.value.clone())?;
        packets.push((change.clone(), encode(&input.address, arg)?));
    }
    packets.sort_by_key(|(c, _)| {
        c.value
            .as_bool()
            .unwrap_or_else(|| c.value.as_f64() != Some(0.))
    });
    Ok(packets)
}
#[tauri::command]
pub fn send(
    state: tauri::State<App>,
    id: String,
    updates: Option<Vec<Change>>,
    generation: u64,
    track: Option<u64>,
    undo: Option<u64>,
    watched: Option<Vec<String>>,
) -> Result<Vec<Change>> {
    let list = state.catalog.lock().unwrap();
    let a = list.iter().find(|a| a.id == id).ok_or("Unknown avatar")?;
    let mut live = state.live.lock().unwrap();
    if live.generation != generation {
        return Err("Avatar changed. Try again.".into());
    }
    let socket = UdpSocket::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let transmit = |bytes: &[u8]| {
        socket
            .send_to(bytes, osc_port(false))
            .map_err(|e| e.to_string())
    };
    let Some(mut changes) = updates else {
        transmit(&encode("/avatar/change", OscType::String(id))?)?;
        return Ok(vec![]);
    };
    // Validate the entire preset before writing its first packet. Snapshot the
    // previous values under the same lock used for inbound OSC and OSCQuery.
    live.watch = None;
    if let Some(token) = undo
        && let Some((_, reactions)) = live.reactions.iter().find(|(id, _)| *id == token)
    {
        changes.extend(reactions.iter().cloned());
    }
    let mut undo = vec![];
    for (change, bytes) in prepare(a, &live, &changes)? {
        transmit(&bytes)?;
        if change.value.is_boolean()
            && live
                .values
                .get(&change.address)
                .is_some_and(|v| v != &change.value)
        {
            live.awaiting.insert(
                change.address.clone(),
                (change.value.clone(), std::time::Instant::now()),
            );
        }
        if let Some(old) = live
            .values
            .insert(change.address.clone(), change.value.clone())
            && !same(&old, &change.value)
        {
            undo.push(Change {
                expected: Some(change.value),
                value: old,
                ..change
            });
        }
    }
    if let Some(token) = track
        && !undo.is_empty()
    {
        let mut candidates: std::collections::HashSet<_> =
            watched.unwrap_or_default().into_iter().collect();
        for c in changes {
            candidates.remove(&c.address);
        }
        let remaining = a
            .controls
            .iter()
            .enumerate()
            .filter(|(_, c)| c.input.kind != "Float" && candidates.contains(&c.input.address))
            .map(|(i, c)| (c.input.address.clone(), i))
            .collect();
        live.watch = Some(Watch {
            started: std::time::Instant::now(),
            remaining,
        });
        live.reactions.push_back((token, vec![]));
        if live.reactions.len() > 20 {
            live.reactions.pop_front();
        }
    }
    Ok(undo)
}
fn same(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() < 0.005,
        _ => a == b,
    }
}
#[test]
fn validate_and_order_preset() {
    let a=parse(r#"{"id":"avtr_abc","parameters":[{"name":"Hat","input":{"address":"/avatar/parameters/Hat","type":"Bool"}},{"name":"Cap","input":{"address":"/avatar/parameters/Cap","type":"Bool"}}]}"#).unwrap();
    let state = Live {
        avatar: a.id.clone(),
        ..Default::default()
    };
    let mut steps: Vec<_> = a
        .controls
        .iter()
        .enumerate()
        .map(|(index, c)| Change {
            index,
            address: c.input.address.clone(),
            value: Value::Bool(index == 0),
            expected: None,
        })
        .collect();
    assert_eq!(prepare(&a, &state, &steps).unwrap()[0].0.index, 1);
    assert!(prepare(&a, &Live::default(), &steps).is_err());
    steps[1].address = steps[0].address.clone();
    assert!(prepare(&a, &state, &steps).is_err());
}
#[test]
fn indirect_changes_capture_the_first_value_only() {
    let mut live = Live::default();
    live.values.insert("coat".into(), Value::Bool(true));
    live.watch = Some(Watch {
        started: std::time::Instant::now(),
        remaining: HashMap::from([("coat".to_owned(), 3)]),
    });
    live.reactions.push_back((7, vec![]));
    live.observed("coat".into(), Value::Bool(false));
    live.observed("coat".into(), Value::Bool(true));
    assert_eq!(live.reactions[0].1.len(), 1);
    assert_eq!(live.reactions[0].1[0].value, true);
    let mut expired = Watch {
        started: std::time::Instant::now() - std::time::Duration::from_secs(1),
        remaining: HashMap::from([("coat".to_owned(), 3)]),
    };
    assert!(expired.take("coat", &Value::Bool(false)).is_none());
}
