//! The rows of the Avatars page, and what an optional VRCXD server adds to them.

use crate::{
    Result,
    model::{Avatar, Profile},
    text::normalize,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub voice: String,
    pub suggestion: String,
    pub saved: bool,
    pub uploaded: String,
    pub updated: String,
    pub author: String,
    pub last_worn: String,
    pub own: bool,
    pub favorite: bool,
}
/// What VRCX knows about an avatar.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VrcxRow {
    pub uploaded: String,
    pub updated: String,
    pub url: String,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VrcxdAvatar {
    pub id: String,
    pub name: String,
    pub author: String,
    pub own: bool,
    pub sources: Vec<String>,
    pub last_worn: String,
}

/// Normalized voice names of an avatar.
pub fn aliases(db: &Profile, id: &str) -> Vec<String> {
    let text = db.aliases.get(id).map_or("", String::as_str);
    text.split(',')
        .map(normalize)
        .filter(|name| !name.is_empty())
        .collect()
}
/// Those with a voice name first, and otherwise in the order of `avatars`.
pub fn rows(
    avatars: &[Avatar],
    db: &Profile,
    vrcx: &HashMap<String, VrcxRow>,
    catalog: &Catalog,
    allowed: bool,
) -> Vec<Row> {
    let mut rows: Vec<Row> = avatars
        .iter()
        .map(|a| {
            let dates = vrcx.get(&a.id).cloned().unwrap_or_default();
            let extras = catalog.get(allowed, &a.id).cloned().unwrap_or_default();
            Row {
                id: a.id.clone(),
                name: a.name.clone(),
                voice: aliases(db, &a.id).join(", "),
                suggestion: normalize(&a.name),
                saved: db.setups.contains_key(&a.id),
                uploaded: dates.uploaded,
                updated: dates.updated,
                author: extras.author,
                last_worn: utc(&extras.last_worn).unwrap_or_default(),
                own: extras.own,
                favorite: extras
                    .sources
                    .iter()
                    .any(|s| s == "favorite" || s == "local_favorite"),
            }
        })
        .collect();
    rows.sort_by_key(|row| row.voice.is_empty());
    rows
}

/// An RFC 3339 time in UTC with milliseconds, which is the form the page sorts and shows. None for
/// anything else.
fn utc(text: &str) -> Option<String> {
    let (date, time) = text.split_once('T')?;
    let at = time.find(['Z', '+', '-'])?;
    let (time, zone) = time.split_at(at);
    let (time, fraction) = match time.split_once('.') {
        Some((time, fraction)) => (time, Some(fraction)),
        None => (time, None),
    };
    let [year, month, day] = numbers(date, '-', [4, 2, 2])?;
    let [hour, minute, second] = numbers(time, ':', [2, 2, 2])?;
    let offset = if zone == "Z" {
        0
    } else {
        let [hours, minutes] = numbers(zone.get(1..)?, ':', [2, 2])?;
        if hours > 23 || minutes > 59 {
            return None;
        }
        (hours * 60 + minutes) * if zone.starts_with('-') { -1 } else { 1 }
    };
    let millis = match fraction {
        Some(f) if f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit()) => return None,
        Some(f) => format!("{f:0<3}").get(..3)?.parse::<i64>().ok()?,
        None => 0,
    };
    let leap = |y: i64| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let length = |y: i64, m: i64| match m {
        2 => 28 + i64::from(leap(y)),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    let valid = (1..=12).contains(&month)
        && (1..=length(year, month)).contains(&day)
        && hour < 24
        && minute < 60
        && second < 60;
    if !valid {
        return None;
    }
    // An offset is less than a day, so it moves the date by one day at most.
    let minutes = hour * 60 + minute - offset;
    let (mut year, mut month, mut day) = (year, month, day + minutes.div_euclid(1440));
    let minutes = minutes.rem_euclid(1440);
    if day < 1 {
        month -= 1;
        if month < 1 {
            (year, month) = (year - 1, 12);
        }
        day = length(year, month);
    } else if day > length(year, month) {
        (month, day) = (month + 1, 1);
        if month > 12 {
            (year, month) = (year + 1, 1);
        }
    }
    (0..=9999).contains(&year).then(|| {
        let (hour, minute) = (minutes / 60, minutes % 60);
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
    })
}
/// Exactly these numbers of digits, with the separator between them.
fn numbers<const N: usize>(text: &str, separator: char, digits: [usize; N]) -> Option<[i64; N]> {
    let mut parts = text.split(separator);
    let mut out = [0; N];
    for (value, count) in out.iter_mut().zip(digits) {
        let part = parts.next()?;
        if part.len() != count || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *value = part.parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}

/// The last answer from VRCXD. `allowed` is passed each time, so switching the permission off hides
/// everything at once. Times are milliseconds from any fixed start.
///
/// It only adds to the avatars in VRChat's own OSC files: V2OSC can't control one that isn't there.
#[derive(Debug, Default)]
pub struct Catalog {
    rows: HashMap<String, VrcxdAvatar>,
    asked: Option<u64>,
    running: bool,
    problem: String,
}
impl Catalog {
    fn get(&self, allowed: bool, id: &str) -> Option<&VrcxdAvatar> {
        self.rows.get(id).filter(|_| allowed)
    }
    /// Whether to ask now: when allowed, not already asking, and at most once a minute.
    pub fn begin(&mut self, allowed: bool, now: u64) -> bool {
        let recent = self.asked.is_some_and(|at| now.saturating_sub(at) < 60_000);
        if !allowed || self.running || recent {
            return false;
        }
        self.asked = Some(now);
        self.running = true;
        true
    }
    /// Takes the answer to `begin`. True when there is something new to show.
    pub fn finish(&mut self, allowed: bool, reply: Result<Vec<VrcxdAvatar>>) -> bool {
        self.running = false;
        self.problem.clear();
        if !allowed {
            // An answer cut off by the switch doesn't count, so switching it on again asks again.
            self.asked = None;
            return false;
        }
        match reply {
            Ok(avatars) => {
                self.rows = avatars.into_iter().map(|a| (a.id.clone(), a)).collect();
                true
            }
            Err(problem) => {
                self.problem = problem;
                false
            }
        }
    }
    /// Fills in the names VRChat's files leave out.
    pub fn name(&self, allowed: bool, avatars: &mut [Avatar]) {
        for a in avatars {
            if matches!(a.name.trim(), "" | "Unnamed")
                && let Some(known) = self.get(allowed, &a.id)
                && !known.name.is_empty()
            {
                a.name = known.name.clone();
            }
        }
    }
    /// The line on the Permissions page.
    pub fn note(&self, allowed: bool, avatars: &[Avatar]) -> String {
        if !allowed {
            String::new()
        } else if self.running {
            "Reading avatars…".into()
        } else if !self.problem.is_empty() {
            self.problem.clone()
        } else if self.asked.is_none() {
            "Reads when you open Avatars.".into()
        } else {
            let here = avatars.iter().filter(|a| self.rows.contains_key(&a.id));
            format!(
                "Read {} avatars. {} of them have VRChat OSC files on this PC and show in Avatars.",
                self.rows.len(),
                here.count()
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn local(rows: &[(&str, &str)]) -> Vec<Avatar> {
        let avatar = |&(id, name): &(&str, &str)| Avatar {
            id: id.into(),
            name: name.into(),
            ..Default::default()
        };
        rows.iter().map(avatar).collect()
    }
    fn known(rows: Value) -> Result<Vec<VrcxdAvatar>> {
        Ok(serde_json::from_value(rows).unwrap())
    }
    fn names(catalog: &Catalog, allowed: bool, avatars: &[Avatar]) -> Vec<String> {
        let mut avatars = avatars.to_vec();
        catalog.name(allowed, &mut avatars);
        avatars.into_iter().map(|a| a.name).collect()
    }
    fn rows_of(catalog: &Catalog, allowed: bool, avatars: &[Avatar]) -> Vec<Row> {
        rows(
            avatars,
            &Profile::default(),
            &HashMap::new(),
            catalog,
            allowed,
        )
    }

    #[test]
    fn the_catalogue_fills_in_names_and_details_for_local_avatars_only() {
        let mut c = Catalog::default();
        let here = local(&[("a", "Unnamed"), ("b", "Mine"), ("c", " ")]);
        assert_eq!(names(&c, true, &here)[0], "Unnamed");
        assert_eq!(c.note(true, &here), "Reads when you open Avatars.");
        assert!(c.begin(true, 0));
        assert!(c.finish(
            true,
            known(json!([
                {"id": "a", "name": "Fox", "author": "Maker", "sources": ["local_favorite"], "lastWorn": "2026-12-01T12:00:00+02:00"},
                {"id": "b", "name": "Other", "own": true, "lastWorn": "nonsense"},
                {"id": "gone", "name": "Not here"},
            ]))
        ));
        assert_eq!(names(&c, true, &here), ["Fox", "Mine", " "]);
        let found = rows_of(&c, true, &here);
        let extras = |r: &Row| (r.author.clone(), r.last_worn.clone(), r.own, r.favorite);
        assert_eq!(
            extras(&found[0]),
            (
                "Maker".into(),
                "2026-12-01T10:00:00.000Z".into(),
                false,
                true
            )
        );
        assert_eq!(
            extras(&found[1]),
            (String::new(), String::new(), true, false)
        );
        assert_eq!(
            extras(&found[2]),
            (String::new(), String::new(), false, false)
        );
        assert!(c.note(true, &here).starts_with("Read 3 avatars. 2 of them"));
        assert_eq!(names(&c, false, &here)[0], "Unnamed");
        assert_eq!(rows_of(&c, false, &here)[0].author, "");
        assert_eq!(c.note(false, &here), "");
    }
    #[test]
    fn it_asks_at_most_once_a_minute_once_at_a_time_and_only_when_allowed() {
        let mut c = Catalog::default();
        assert!(!c.begin(false, 0));
        assert!(c.begin(true, 0));
        assert!(!c.begin(true, 0));
        assert!(!c.begin(true, 90_000));
        assert!(c.finish(true, Ok(vec![])));
        assert!(!c.begin(true, 59_999));
        assert!(c.begin(true, 60_000));
    }
    #[test]
    fn a_server_that_is_down_leaves_a_note_and_keeps_what_was_read() {
        let mut c = Catalog::default();
        assert!(c.begin(true, 0));
        assert!(c.finish(true, known(json!([{"id": "a", "name": "Fox"}]))));
        assert!(c.begin(true, 60_000));
        assert!(!c.finish(true, Err("VRCXD did not answer".into())));
        assert_eq!(c.note(true, &[]), "VRCXD did not answer");
        assert_eq!(names(&c, true, &local(&[("a", "")])), ["Fox"]);
    }
    #[test]
    fn an_answer_that_comes_after_the_switch_went_off_is_dropped() {
        let mut c = Catalog::default();
        assert!(c.begin(true, 0));
        assert_eq!(c.note(true, &[]), "Reading avatars…");
        assert!(!c.finish(false, known(json!([{"id": "a", "name": "Fox"}]))));
        assert_eq!(names(&c, true, &local(&[("a", "")])), [""]);
        assert!(c.begin(true, 1));
        assert!(c.finish(true, Ok(vec![])));
    }
    #[test]
    fn a_time_that_is_not_rfc_3339_is_unknown() {
        for text in [
            "",
            "T",
            "nonsense",
            "2026-12-01",
            "2026-12-01T10:00:00",
            "2026-12-01 10:00:00Z",
            "2026-02-29T10:00:00Z",
            "2026-13-01T10:00:00Z",
            "2026-12-01T24:00:00Z",
            "2026-12-01T10:00:00.Z",
            "2026-12-01T10:00:00.é1Z",
            "2026-12-01T10:00:00Zé",
            "2026-12-01T10:00:00+2:00",
            "2026-12-01T10:00:00+0200",
            "2026-12-01T10:00:00+é",
            "+026-12-01T10:00:00Z",
            "0000-01-01T00:00:00+01:00",
            "9999-12-31T23:59:59-01:00",
        ] {
            assert_eq!(utc(text), None, "{text}");
        }
        let long = "2025-01-01T00:30:00.98765432109876543210+01:00";
        assert_eq!(utc(long).as_deref(), Some("2024-12-31T23:30:00.987Z"));
    }

    #[derive(Deserialize)]
    struct Fixture {
        sessions: Vec<Session>,
    }
    #[derive(Deserialize)]
    struct Session {
        avatars: Vec<Avatar>,
        db: Profile,
        vrcx: HashMap<String, VrcxRow>,
        steps: Vec<Step>,
    }
    #[derive(Deserialize)]
    struct Step {
        allowed: bool,
        now: u64,
        /// Whether `begin` asks. Absent when this step answers instead.
        begins: Option<bool>,
        reply: Option<Vec<VrcxdAvatar>>,
        problem: Option<String>,
        fresh: Option<bool>,
        names: Vec<String>,
        note: String,
        rows: Value,
    }
    /// Answers of the old JavaScript.
    #[test]
    fn sessions_match_the_old_program() {
        let f: Fixture =
            serde_json::from_str(include_str!("../tests/fixtures/library.json")).unwrap();
        for s in f.sessions {
            let mut c = Catalog::default();
            for step in s.steps {
                if let Some(begins) = step.begins {
                    assert_eq!(c.begin(step.allowed, step.now), begins);
                } else {
                    let reply = step.reply.ok_or(step.problem.unwrap_or_default());
                    assert_eq!(Some(c.finish(step.allowed, reply)), step.fresh);
                }
                let mut avatars = s.avatars.clone();
                c.name(step.allowed, &mut avatars);
                let named: Vec<_> = avatars.iter().map(|a| a.name.clone()).collect();
                assert_eq!(named, step.names);
                assert_eq!(c.note(step.allowed, &avatars), step.note);
                let got = rows(&avatars, &s.db, &s.vrcx, &c, step.allowed);
                assert_eq!(json!(got), step.rows);
            }
        }
    }
}
