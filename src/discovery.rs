//! Which of an avatar's parameters are toggles, and what to call them.

use crate::scan::RawAvatar;
use regex::Regex;
use std::{collections::HashMap, sync::LazyLock};
use v2osc_core::{
    model::{Avatar, Control, Kind, Other, Parameter},
    names::clean,
};

static PREFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:VF\d+_|VF_[A-Za-z0-9]{8}_)+").unwrap());
static NOISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"/Latched$|_(IsPosed|IsGrabbed|Angle|Stretch|Squish)$|CollisionTag|TC_current|^OGB|^pcs/(contact|local|output|satisfaction|reset)|^Go/|^FT/v2|^State/|^VFH/|^VF |SyncData|SyncIndex|SyncPointer|_Driver|\$synthetic|[Cc]ontact|_CNST_|SPS_PLAYER_ID|^APS_(Pose|Hand)|HasLoaded|RemoteModeActive|IsLocal|MuteSelf|InStation|Earmuffs|IsOnFriendsList|VRMode|^(AFK|Seated|Grounded)$").unwrap()
});
fn group(s: &str) -> String {
    match s.to_lowercase().as_str() {
        "aps" | "pcs" | "mpb" | "sps" => s.to_uppercase(),
        "ft" => "Face Tracking".into(),
        "shf" | "sh f" => "Shadow Field".into(),
        _ => clean(s),
    }
}
pub fn describe(a: &RawAvatar) -> Avatar {
    let mut params = vec![];
    let mut controls = vec![];
    let mut shortest = HashMap::new();
    let mut systems = HashMap::new();
    static COPY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(VF\d+_)+").unwrap());
    for c in &a.controls {
        let key = COPY.replace(&c.name, "");
        let size = shortest.entry(key).or_insert(usize::MAX);
        *size = (*size).min(c.name.len());
    }
    for name in shortest.keys() {
        let base = PREFIX.replace(name, "");
        if !base.contains('/')
            && !NOISE.is_match(&base)
            && let Some((head, _)) = base.split_once('_')
        {
            *systems.entry(head.to_owned()).or_insert(0) += 1;
        }
    }
    for (index, c) in a.controls.iter().enumerate() {
        let key = PREFIX.replace(&c.name, "");
        let mut parts: Vec<_> = key.split('/').collect();
        let last = parts.pop().unwrap_or_default();
        let main = matches!(parts.first(), Some(&"Toggle" | &"Radial" | &"Button"));
        let system = last
            .split_once('_')
            .filter(|(head, _)| parts.is_empty() && systems.get(*head).copied().unwrap_or(0) >= 3);
        let mut name = clean(system.map_or(last, |(_, label)| label));
        if name.is_empty() {
            name = last.to_owned()
        }
        let menu = if let Some((head, _)) = system {
            group(head)
        } else if main && parts.len() > 1 {
            let m = clean(parts.last().unwrap());
            m.trim_end_matches(" Menu").to_string()
        } else if !main && !parts.is_empty() {
            parts
                .iter()
                .map(|s| group(s))
                .collect::<Vec<_>>()
                .join(" › ")
        } else {
            "Other".into()
        };
        let param = Parameter {
            param: c.name.clone(),
            key: key.to_string(),
            index,
            kind: c.input.kind,
            address: c.input.address.clone(),
            label: format!("{menu} › {name}"),
            other: Other::new(),
        };
        params.push(param.clone());
        if key.ends_with("/Latched")
            || shortest[&COPY.replace(&c.name, "")] < c.name.len()
            || (main && c.name != key)
            || (!main && c.input.kind != Kind::Bool)
            || (!main && NOISE.is_match(&key))
        {
            continue;
        }
        controls.push(Control {
            param: param.param,
            key: Some(param.key),
            index: Some(index),
            kind: Some(param.kind),
            address: Some(param.address),
            label: Some(param.label),
            menu: Some(menu.clone()),
            menu_was: Some(menu),
            name,
            main,
            voice: Some(true),
            ..Default::default()
        })
    }
    controls.sort_by_cached_key(|c| {
        let menu = c.menu.as_deref().unwrap_or_default();
        if c.main {
            (0, String::new())
        } else {
            (if menu == "Other" { 2 } else { 1 }, menu.to_lowercase())
        }
    });
    Avatar {
        id: a.id.clone(),
        name: a.name.clone(),
        params,
        controls,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::{Input, RawControl};

    #[test]
    fn labels() {
        assert_eq!(clean("(s-b)ShoulderPadL"), "Shoulder Pad Left");
    }
    #[test]
    fn grouping_and_duplicate_tags() {
        let mut a = RawAvatar {
            id: "avtr_aa".into(),
            name: "Test".into(),
            controls: vec![],
        };
        for name in [
            "VF12_Feet/Anklet",
            "VF34_VF12_Feet/Anklet",
            "Hat",
            "APS_HideBody",
            "APS_AllowGrab",
            "APS_LockHandle",
            "APS_HandR",
            "VF_aaaaaaaa_Pocket",
            "VF_bbbbbbbb_Pocket",
            "Toggle/TOP Menu/Dress",
            "Go/Jump",
            "tail_IsGrabbed",
            "VF34_SyncData1",
            "Viseme",
        ] {
            a.controls.push(RawControl {
                name: name.into(),
                input: Input {
                    kind: if name == "Viseme" {
                        Kind::Int
                    } else {
                        Kind::Bool
                    },
                    address: format!("/avatar/parameters/{name}"),
                },
            });
        }
        let view = describe(&a);
        let items = &view.controls;
        assert_eq!(items.len(), 8);
        assert_eq!(items[0].menu.as_deref(), Some("Top"));
        assert_eq!(items[1].menu.as_deref(), Some("APS"));
        assert_eq!(items[4].param, "VF12_Feet/Anklet");
        assert_eq!(view.params.len(), 14);
    }
    #[test]
    fn long_tags_and_bare_ones_are_not_part_of_the_name() {
        let input = |name: &str| RawControl {
            name: name.into(),
            input: Input {
                kind: Kind::Bool,
                address: format!("/avatar/parameters/{name}"),
            },
        };
        let a = RawAvatar {
            id: "avtr_aa".into(),
            name: "Test".into(),
            controls: ["VF_a1b2c3d4_Pocket", "VF_Anklet"].map(input).into(),
        };
        let found = describe(&a).controls;
        let found = found.iter().map(|c| (c.key.as_deref().unwrap(), &*c.name));
        assert!(found.eq([("Pocket", "Pocket"), ("VF_Anklet", "Anklet")]));
    }
}
