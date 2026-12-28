use super::*;
use regex::Regex;
use serde_json::json;
use std::sync::LazyLock;
static PREFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:VF\d*_|VF_[A-Za-z0-9]{8}_)+").unwrap());
static NOISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"/Latched$|_(IsPosed|IsGrabbed|Angle|Stretch|Squish)$|CollisionTag|TC_current|^OGB|^pcs/(contact|local|output|satisfaction|reset)|^Go/|^FT/v2|^State/|^VFH/|^VF |SyncData|SyncIndex|SyncPointer|_Driver|\$synthetic|[Cc]ontact|_CNST_|SPS_PLAYER_ID|^APS_(Pose|Hand)|HasLoaded|RemoteModeActive|IsLocal|MuteSelf|InStation|Earmuffs|IsOnFriendsList|VRMode|^(AFK|Seated|Grounded)$").unwrap()
});
fn clean(s: &str) -> String {
    static TAG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"<[^>]*>|-color=#?\w+-|--color-|^\([^)]*\)|^[a-zA-Z]:").unwrap()
    });
    let mut prev = ' ';
    let mut out = String::new();
    for c in TAG.replace_all(s, "").chars() {
        if matches!(c, '\'' | '’') {
            continue;
        }
        if (prev.is_ascii_lowercase() && c.is_ascii_uppercase())
            || (prev.is_ascii_alphabetic() && c.is_ascii_digit())
        {
            out.push(' ')
        }
        out.push(if c.is_alphanumeric() || matches!(c, '&' | '+') {
            c
        } else {
            ' '
        });
        prev = c;
    }
    let mut words = out
        .split_whitespace()
        .map(|s| {
            let mut c = s.chars();
            c.next().unwrap().to_uppercase().to_string() + &c.as_str().to_lowercase()
        })
        .collect::<Vec<_>>();
    if words.len() > 1
        && let Some(last) = words.last_mut()
    {
        match last.as_str() {
            "L" => *last = "Left".into(),
            "R" => *last = "Right".into(),
            _ => {}
        }
    }
    let name = words.join(" ");
    match name.as_str() {
        "C Eyes" => "Eye Color".into(),
        "Furcoat" => "Fur Coat".into(),
        "Physbones" => "Phys Bones".into(),
        "Sps Plug" => "Plug".into(),
        _ => name,
    }
}
fn group(s: &str) -> String {
    match s.to_lowercase().as_str() {
        "aps" | "pcs" | "mpb" | "sps" => s.to_uppercase(),
        "ft" => "Face Tracking".into(),
        "shf" | "sh f" => "Shadow Field".into(),
        _ => clean(s),
    }
}
pub fn describe(a: &Avatar) -> Value {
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
        let mut param = json!({"index":index,"param":c.name,"key":key,"label":format!("{menu} › {name}"),"address":c.input.address,"type":c.input.kind});
        params.push(param.clone());
        if key.ends_with("/Latched")
            || shortest[&COPY.replace(&c.name, "")] < c.name.len()
            || (main && c.name != key)
            || (!main && c.input.kind != "Bool")
            || (!main && NOISE.is_match(&key))
        {
            continue;
        }
        param.as_object_mut().unwrap().extend(json!({"menu":menu,"menu_was":menu,"name":name,"inverted":false,"main":main,"use":true,"also":[],"extra":[],"custom":false,"removed":false}).as_object().unwrap().clone());
        controls.push(param)
    }
    controls.sort_by_key(|c| {
        if c["main"] == true {
            (0, String::new())
        } else {
            (
                if c["menu"] == "Other" { 2 } else { 1 },
                c["menu"].as_str().unwrap().to_lowercase(),
            )
        }
    });
    json!({"id":a.id,"name":a.name,"params":params,"controls":controls})
}
#[test]
fn labels() {
    assert_eq!(clean("(s-b)ShoulderPadL"), "Shoulder Pad Left");
}
#[test]
fn grouping_and_duplicate_tags() {
    let mut a = Avatar {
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
        a.controls.push(Control {
            name: name.into(),
            input: Input {
                kind: if name == "Viseme" { "Int" } else { "Bool" }.into(),
                address: format!("/avatar/parameters/{name}"),
            },
        });
    }
    let view = describe(&a);
    let items = view["controls"].as_array().unwrap();
    assert_eq!(items.len(), 8);
    assert_eq!(items[0]["menu"], "Top");
    assert_eq!(items[1]["menu"], "APS");
    assert_eq!(items[4]["param"], "VF12_Feet/Anklet");
    assert_eq!(view["params"].as_array().unwrap().len(), 14);
}
