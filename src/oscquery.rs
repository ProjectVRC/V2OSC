//! VRChat's own list of values over HTTP, for what its OSC messages didn't say.

use crate::{
    osc::{Live, MUTE, Osc, lock},
    ports,
};
use serde_json::Value;
use std::{io::Read, sync::Arc, time::Duration};
use v2osc_core::{actions::game_data, model::Values};

fn collect(node: &Value, map: &mut Values) {
    if let Some(addr) = node["FULL_PATH"].as_str()
        && (addr.starts_with("/avatar/") || addr.starts_with("/usercamera/"))
        && let Some(v) = node["VALUE"].get(0)
    {
        map.insert(addr.into(), v.clone());
    }
    if let Some(children) = node["CONTENTS"].as_object() {
        for child in children.values() {
            collect(child, map)
        }
    }
}
/// Takes over what VRChat answered, except where an OSC message has said something newer.
/// `before` is what was known when the question was sent.
fn merge(now: &mut Live, before: &Live, id: String, map: Values) {
    if now.generation != before.generation {
        return;
    }
    let other = now.avatar != id;
    if other {
        if now.changed_at.is_some_and(|t| t.elapsed().as_secs() < 10) {
            return;
        }
        now.wear(id);
    }
    let flipped = now.flips.len();
    for (k, v) in map {
        // Asked before the mute button was pressed, so this answer is from before it as well.
        if k == MUTE && now.awaiting.contains_key(MUTE) && !before.awaiting.contains_key(MUTE) {
            continue;
        }
        if other || now.values.get(&k) == before.values.get(&k) {
            // A first look at a value says nothing about it having changed.
            let moves = if now.values.contains_key(&k) {
                usize::MAX
            } else {
                now.moves.len()
            };
            now.observed(k, v);
            now.moves.truncate(moves);
        }
    }
    // An answer has no order of its own, so what ended goes before what began.
    let place = |key: &str| game_data().triggers.iter().position(|r| r.0 == key);
    now.flips[flipped..].sort_by_key(|(key, on)| (*on, place(key)));
}
pub fn poll(osc: Arc<Osc>) {
    std::thread::spawn(move || {
        let Ok(client) = reqwest::blocking::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(1))
            .redirect(reqwest::redirect::Policy::none())
            .build()
        else {
            return;
        };
        let mut misses = 0;
        loop {
            let before = lock(&osc.live).clone();
            misses += 1;
            for port in ports::vrchat() {
                let Ok(resp) = client.get(format!("http://127.0.0.1:{port}/")).send() else {
                    continue;
                };
                let Ok(tree) = serde_json::from_reader::<_, Value>(resp.take(8000000)) else {
                    continue;
                };
                let mut map = Values::new();
                collect(&tree, &mut map);
                let Some(Value::String(id)) = map.remove("/avatar/change") else {
                    continue;
                };
                misses = 0;
                osc.update(|now| merge(now, &before, id, map));
                break;
            }
            if misses >= 3 {
                osc.update(|now| {
                    if !now.avatar.is_empty()
                        && now.last_packet.is_none_or(|t| t.elapsed().as_secs() > 10)
                    {
                        *now = Live {
                            generation: now.generation + 1,
                            error: now.error.clone(),
                            ..Default::default()
                        };
                    }
                });
            }
            std::thread::sleep(Duration::from_secs(3));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn oscquery_tree() {
        let tree = json!({"CONTENTS":{"avatar":{"CONTENTS":{"change":{"FULL_PATH":"/avatar/change","VALUE":["avtr_abc"]}}},"other":{"FULL_PATH":"/input/Jump","VALUE":[1]}}});
        let mut map = Values::new();
        collect(&tree, &mut map);
        assert_eq!(map.len(), 1);
        assert_eq!(map["/avatar/change"], "avtr_abc");
    }
    #[test]
    fn an_answer_never_replaces_something_newer() {
        let values =
            |on: bool| Values::from([("hat".into(), json!(on)), ("cap".into(), json!(on))]);
        let mut now = Live::default();
        merge(&mut now, &Live::default(), "avtr_a".into(), values(false));
        assert_eq!((now.generation, now.values.len()), (1, 2));
        let before = now.clone();
        now.observed("hat".into(), json!(true));
        merge(
            &mut now,
            &before,
            "avtr_a".into(),
            Values::from([("hat".into(), json!(false)), ("cap".into(), json!(true))]),
        );
        assert_eq!(
            (&now.values["hat"], &now.values["cap"]),
            (&json!(true), &json!(true))
        );
        // The avatar changed while VRChat was answering, or an instant before it.
        now.wear("avtr_b".into());
        merge(&mut now, &before, "avtr_a".into(), values(true));
        now.changed_at = Some(std::time::Instant::now());
        let before = now.clone();
        merge(&mut now, &before, "avtr_a".into(), values(true));
        assert_eq!((now.avatar.as_str(), now.values.len()), ("avtr_b", 0));
    }
    #[test]
    fn what_ended_goes_before_what_began_in_one_answer() {
        let states = |afk: bool, seated: bool| {
            let at = |name: &str| format!("/avatar/parameters/{name}");
            Values::from([
                (at("AFK"), json!(afk)),
                (at("Seated"), json!(seated)),
                (at("IsLocal"), json!(true)),
            ])
        };
        // The values come in any order.
        for _ in 0..20 {
            let mut now = Live::default();
            let mut answer = |values| {
                let before = now.clone();
                merge(&mut now, &before, "avtr_a".into(), values);
                (
                    std::mem::take(&mut now.flips),
                    std::mem::take(&mut now.moves).len(),
                )
            };
            assert_eq!(answer(states(false, true)), (vec![], 0));
            let flips = [
                vec![("sit", false), ("afk", true)],
                vec![("afk", false), ("sit", true)],
            ];
            assert_eq!(answer(states(true, false)), (flips[0].clone(), 2));
            assert_eq!(answer(states(false, true)), (flips[1].clone(), 2));
        }
    }
    #[test]
    fn an_answer_from_before_the_mute_button_was_pressed_says_nothing() {
        let muted = |on: bool| Values::from([(MUTE.into(), json!(on))]);
        let mut now = Live::default();
        merge(&mut now, &Live::default(), "avtr_a".into(), muted(false));
        let before = now.clone();
        now.mute_heard = false;
        let pressed = (json!(true), std::time::Instant::now());
        now.awaiting.insert(MUTE.into(), pressed);
        merge(&mut now, &before, "avtr_a".into(), muted(false));
        assert!(!now.mute_heard);
        // The next question was sent after it, so its answer counts.
        let before = now.clone();
        merge(&mut now, &before, "avtr_a".into(), muted(true));
        assert!(now.mute_heard && now.awaiting.is_empty());
    }
}
