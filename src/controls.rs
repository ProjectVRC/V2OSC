//! Sending an avatar's controls to VRChat.

use crate::{
    Result,
    osc::{self, Live, Osc},
};
use rosc::OscType;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    time::Instant,
};
use v2osc_core::{
    model::{Avatar, Kind},
    setup::Update,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub index: usize,
    pub address: String,
    pub value: Value,
    /// What we sent, on the changes that undo it.
    pub expected: Option<Value>,
}
impl From<&Update> for Change {
    fn from(u: &Update) -> Self {
        Change {
            index: u.index,
            address: u.address.clone(),
            value: u.value.clone(),
            expected: None,
        }
    }
}

/// Toggles that flip right after ours, because the avatar links them. Undo puts them back too.
#[derive(Clone)]
pub struct Watch {
    started: Instant,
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
/// What undo has to know about a send.
#[derive(Default)]
pub enum Track {
    #[default]
    No,
    /// Remember under this number what else flips among these addresses.
    React(u64, Vec<String>),
    /// Also put back what reacted to that number.
    Undo(u64),
}

pub fn typed(kind: Kind, value: &Value) -> Result<OscType> {
    let whole = || {
        let n = value.as_f64()?;
        (n.fract() == 0. && (0.0..=255.).contains(&n)).then_some(n as i32)
    };
    match kind {
        Kind::Bool => value.as_bool().map(OscType::Bool),
        Kind::Int => whole().map(OscType::Int),
        Kind::Float => value
            .as_f64()
            .filter(|n| (0.0..=1.0).contains(n))
            .map(|v| OscType::Float(v as f32)),
    }
    .ok_or("Invalid control value".into())
}
fn prepare(a: &Avatar, live: &Live, changes: &[Change]) -> Result<Vec<(Change, Vec<u8>)>> {
    if live.avatar != a.id {
        return Err("Wear this avatar first".into());
    }
    let mut seen = HashSet::new();
    let mut packets = vec![];
    for change in changes {
        let input = a.params.get(change.index).ok_or("Missing control")?;
        if change.address != input.address {
            return Err("Avatar file changed. Reopen the editor.".into());
        }
        if !seen.insert(&input.address) {
            return Err("Duplicate destination".into());
        }
        let arg = typed(input.kind, &change.value)?;
        packets.push((change.clone(), osc::encode(&input.address, vec![arg])?));
    }
    packets.sort_by_key(|(c, _)| {
        c.value
            .as_bool()
            .unwrap_or_else(|| c.value.as_f64() != Some(0.))
    });
    Ok(packets)
}
fn check(live: &Live, generation: u64) -> Result<()> {
    if live.generation != generation {
        return Err("Avatar changed. Try again.".into());
    }
    Ok(())
}
/// Asks VRChat to switch avatars. It confirms with `/avatar/change`, or does nothing.
pub fn wear(osc: &Osc, id: &str, generation: u64) -> Result<()> {
    let live = osc::lock(&osc.live);
    check(&live, generation)?;
    osc.transmit(&osc::encode(
        "/avatar/change",
        vec![OscType::String(id.into())],
    )?)
}
/// Sends all of the changes or, when any of them is wrong, none. Returns what puts them back.
pub fn send(
    osc: &Osc,
    a: &Avatar,
    mut changes: Vec<Change>,
    generation: u64,
    track: Track,
) -> Result<Vec<Change>> {
    let mut live = osc::lock(&osc.live);
    check(&live, generation)?;
    // Validate the entire preset before writing its first packet. Snapshot the
    // previous values under the same lock used for inbound OSC and OSCQuery.
    live.watch = None;
    if let Track::Undo(token) = &track
        && let Some((_, reactions)) = live.reactions.iter().find(|(id, _)| id == token)
    {
        changes.extend(reactions.iter().cloned());
    }
    let mut undo = vec![];
    for (change, bytes) in prepare(a, &live, &changes)? {
        osc.transmit(&bytes)?;
        if change.value.is_boolean()
            && live
                .values
                .get(&change.address)
                .is_some_and(|v| v != &change.value)
        {
            live.awaiting
                .insert(change.address.clone(), (change.value.clone(), osc.now()));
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
    if let Track::React(token, watched) = track
        && !undo.is_empty()
    {
        let mut candidates: HashSet<_> = watched.into_iter().collect();
        for c in changes {
            candidates.remove(&c.address);
        }
        let remaining = a
            .params
            .iter()
            .enumerate()
            .filter(|(_, p)| p.kind != Kind::Float && candidates.contains(&p.address))
            .map(|(i, p)| (p.address.clone(), i))
            .collect();
        live.watch = Some(Watch {
            started: Instant::now(),
            remaining,
        });
        live.reactions.push_back((token, vec![]));
        if live.reactions.len() > 20 {
            live.reactions.pop_front();
        }
    }
    Ok(undo)
}
/// Close enough that nobody would see a difference.
pub fn same(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() < 0.005,
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{discovery::describe, scan::parse};
    use std::time::Duration;

    #[test]
    fn check_types() {
        assert_eq!(
            typed(Kind::Bool, &true.into()).unwrap(),
            OscType::Bool(true)
        );
        assert_eq!(typed(Kind::Int, &2.0.into()).unwrap(), OscType::Int(2));
        assert!(typed(Kind::Float, &2.into()).is_err());
        assert!(typed(Kind::Int, &0.5.into()).is_err());
        assert!(typed(Kind::Int, &256.into()).is_err());
        assert!(typed(Kind::Bool, &1.into()).is_err());
    }
    #[test]
    fn validate_and_order_preset() {
        let a = describe(&parse(r#"{"id":"avtr_abc","parameters":[{"name":"Hat","input":{"address":"/avatar/parameters/Hat","type":"Bool"}},{"name":"Cap","input":{"address":"/avatar/parameters/Cap","type":"Bool"}}]}"#).unwrap());
        let state = Live {
            avatar: a.id.clone(),
            ..Default::default()
        };
        let mut steps: Vec<_> = a
            .params
            .iter()
            .enumerate()
            .map(|(index, p)| Change {
                index,
                address: p.address.clone(),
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
            started: Instant::now(),
            remaining: HashMap::from([("coat".to_owned(), 3)]),
        });
        live.reactions.push_back((7, vec![]));
        live.observed("coat".into(), Value::Bool(false));
        live.observed("coat".into(), Value::Bool(true));
        assert_eq!(live.reactions[0].1.len(), 1);
        assert_eq!(live.reactions[0].1[0].value, true);
        let mut expired = Watch {
            started: Instant::now() - Duration::from_secs(1),
            remaining: HashMap::from([("coat".to_owned(), 3)]),
        };
        assert!(expired.take("coat", &Value::Bool(false)).is_none());
    }
}
