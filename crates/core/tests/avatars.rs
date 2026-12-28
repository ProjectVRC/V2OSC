//! What a save does to other avatars, to a later upload of the same one, and to changes made since
//! the page was opened. Ported from the tests of the Python app, with the sequences that once lost
//! something.

use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::HashMap;
use v2osc_core::{
    model::{Avatar, Control, Editor, Profile, SaveActions, Shown},
    names::clean,
    setup::{changes, editor, key_of, save_setup},
};

const A: &str = "avtr_00000000-0000-0000-0000-00000000000a";
const B: &str = "avtr_00000000-0000-0000-0000-00000000000b";

fn read<T: DeserializeOwned>(value: Value) -> T {
    serde_json::from_value(value).unwrap()
}
/// An avatar as the scan describes it: switches are listed, and other types or "/Latched" are not.
/// "Name:Float" gives a type.
fn avatar(id: &str, params: &[&str]) -> Avatar {
    let mut all = Vec::new();
    let mut listed = Vec::new();
    for (index, entry) in params.iter().enumerate() {
        let (param, kind) = entry.split_once(':').unwrap_or((entry, "Bool"));
        let key = key_of(param);
        let mut folders: Vec<&str> = key.split('/').collect();
        folders.pop();
        let menu = match folders[..] {
            [] | ["Toggle" | "Radial"] => "Other".to_owned(),
            ["Toggle" | "Radial", .., last] => clean(last).trim_end_matches(" Menu").to_owned(),
            [..] => {
                let folders: Vec<_> = folders.iter().map(|f| clean(f)).collect();
                folders.join(" › ")
            }
        };
        let main = param.starts_with("Toggle/") || param.starts_with("Radial/");
        let p = json!({"param": param, "key": key, "index": index, "type": kind,
            "address": format!("/avatar/parameters/{param}"), "label": key});
        let spare = |other: &&str| other.len() < param.len() && param.ends_with(other);
        let spare = param.starts_with("VF") && params.iter().any(spare);
        if (main || kind == "Bool") && !param.ends_with("/Latched") && !spare {
            let mut c = p.clone();
            c["name"] = clean(&key).into();
            c["menu"] = menu.clone().into();
            c["menu_was"] = menu.into();
            c["main"] = main.into();
            c["use"] = true.into();
            listed.push(c);
        }
        all.push(p);
    }
    read(json!({"id": id, "name": id, "params": all, "controls": listed}))
}
/// The page, with what it was opened with.
struct Page {
    view: Editor,
    actions: SaveActions,
}
impl Page {
    fn open(db: &Profile, avatar: &Avatar) -> Self {
        let view = editor(avatar, db);
        let shown = view.controls.iter().map(|c| Shown {
            param: c.param.clone(),
            name: c.name.clone(),
            source: c.source.clone(),
        });
        let actions = SaveActions {
            shown: Some(shown.collect()),
            ..SaveActions::default()
        };
        Page { view, actions }
    }
    fn row(&mut self, param: &str) -> &mut Control {
        let mut rows = self.view.controls.iter_mut();
        rows.find(|c| c.param == param).unwrap()
    }
    fn add(&mut self, param: &str, name: &str, shared: bool) -> &mut Control {
        let row = json!({"param": param, "name": name, "menu": "Added", "use": true,
            "custom": true, "shared": shared});
        self.view.controls.push(read(row));
        self.view.controls.last_mut().unwrap()
    }
    /// The button, which says so when it was for all avatars.
    fn delete(&mut self, param: &str) {
        let source = self.row(param).source.clone();
        self.actions.deleted.extend(source);
        self.drop_row(param);
    }
    fn drop_row(&mut self, param: &str) {
        self.view.controls.retain(|c| c.param != param);
    }
    fn preset(&mut self, name: &str, global: bool, param: &str, value: Value) {
        let steps = json!([{"param": param, "value": value}]);
        let preset = json!({"name": name, "global": global, "steps": steps});
        self.view.presets.push(read(preset));
    }
    fn save(self, db: &mut Profile, avatar: &Avatar) {
        let v = self.view;
        save_setup(db, avatar, v.controls, v.presets, &self.actions);
        // What is written to the file has to say the same.
        *db = read(json!(db));
    }
}
fn save(db: &mut Profile, avatar: &Avatar, edit: impl FnOnce(&mut Page)) {
    let mut page = Page::open(db, avatar);
    edit(&mut page);
    page.save(db, avatar);
}
fn add(db: &mut Profile, avatar: &Avatar, param: &str, name: &str, shared: bool) {
    save(db, avatar, |page| {
        page.add(param, name, shared);
    });
}
fn row(db: &Profile, avatar: &Avatar, param: &str) -> Control {
    let mut rows = editor(avatar, db).controls.into_iter();
    rows.find(|c| c.param == param).unwrap()
}
fn names(db: &Profile, avatar: &Avatar) -> Vec<String> {
    let rows = editor(avatar, db).controls.into_iter();
    rows.map(|c| c.name).collect()
}
fn everywhere(db: &Profile) -> Vec<(&str, &str)> {
    let rows = db.shared.iter();
    rows.map(|c| (c.param.as_str(), c.name.as_str())).collect()
}
fn steps(db: &Profile, avatar: &Avatar) -> Vec<String> {
    let presets = editor(avatar, db).presets.into_iter();
    presets.flat_map(|p| p.steps).map(|s| s.param).collect()
}
const NONE: [&str; 0] = [];

#[test]
fn stopping_sharing_gives_other_avatars_their_own_settings_back() {
    let a = avatar(A, &["VF1_Hat"]);
    let b = avatar(B, &["VF2_Hat", "VF2_Cape", "My/Latched"]);
    let mut db = Profile::default();
    save(&mut db, &b, |page| {
        page.row("VF2_Hat").also = vec!["beanie".into()];
        page.row("VF2_Cape").removed = true;
        page.add("My/Latched", "Mine", false);
    });
    save(&mut db, &a, |page| {
        page.row("VF1_Hat").shared = true;
        page.row("VF1_Hat").name = "Cap".into();
    });
    assert_eq!(row(&db, &b, "VF2_Hat").name, "Cap");
    save(&mut db, &b, |_| {}); // something else, while it is shared
    save(&mut db, &a, |page| page.row("VF1_Hat").shared = false);
    let hat = row(&db, &b, "VF2_Hat");
    assert_eq!((hat.name.as_str(), hat.shared), ("Hat", false));
    assert_eq!(hat.also, ["beanie"]);
    assert!(row(&db, &b, "VF2_Cape").removed);
    assert_eq!(row(&db, &b, "My/Latched").name, "Mine");
    // The name was set for all avatars, not a rename of the toggle.
    assert!(db.renames.is_empty(), "{:?}", db.renames);
}
#[test]
fn unsharing_elsewhere_leaves_the_control_where_you_made_it() {
    let a = avatar(A, &["VF1_Glow:Float"]);
    let b = avatar(B, &["VF2_Glow:Float"]);
    let mut db = Profile::default();
    add(&mut db, &a, "VF1_Glow", "Shine", true);
    save(&mut db, &b, |page| page.row("VF2_Glow").shared = false);
    assert_eq!(everywhere(&db), []);
    assert_eq!(names(&db, &a), ["Shine"]);
    assert_eq!(names(&db, &b), ["Shine"]);
}
#[test]
fn deleting_elsewhere_also_removes_it_where_you_made_it() {
    for resaved in [false, true] {
        let a = avatar(A, &["VF1_Glow:Float"]);
        let b = avatar(B, &["VF5_Glow:Float"]);
        let mut db = Profile::default();
        add(&mut db, &a, "VF1_Glow", "Shine", true);
        // Also after another upload.
        let a = avatar(A, &["VF2_Glow:Float"]);
        assert_eq!(names(&db, &a), ["Shine"]);
        if resaved {
            save(&mut db, &a, |_| {});
        }
        save(&mut db, &b, |page| page.delete("VF5_Glow"));
        assert_eq!(everywhere(&db), []);
        assert_eq!(names(&db, &a), NONE);
        assert_eq!(names(&db, &b), NONE);
    }
}
#[test]
fn deleting_from_all_avatars_removes_the_same_control_added_separately() {
    let (a, b) = (avatar(A, &["Glow:Float"]), avatar(B, &["Glow:Float"]));
    let mut db = Profile::default();
    add(&mut db, &a, "Glow", "Shine", false);
    add(&mut db, &b, "Glow", "shine", true);
    save(&mut db, &b, |page| page.delete("Glow"));
    assert_eq!(names(&db, &a), NONE);
    assert_eq!(names(&db, &b), NONE);
}
#[test]
fn deleting_spares_a_different_control_on_the_same_parameter() {
    for (name, kind) in [("Other", "Float"), ("Shine", "Int")] {
        let a = avatar(A, &["Glow:Float"]);
        let b = avatar(B, &[&format!("Glow:{kind}")]);
        let mut db = Profile::default();
        add(&mut db, &b, "Glow", name, false);
        add(&mut db, &a, "Glow", "Shine", true);
        save(&mut db, &a, |page| page.delete("Glow"));
        assert_eq!(names(&db, &b), [name]);
    }
}
#[test]
fn pointing_it_at_something_else_spares_the_ones_added_separately() {
    let a = avatar(A, &["Glow:Float", "Hue:Float"]);
    let b = avatar(B, &["Glow:Float"]);
    let mut db = Profile::default();
    add(&mut db, &b, "Glow", "Shine", false);
    add(&mut db, &a, "Glow", "Shine", true);
    save(&mut db, &a, |page| {
        let row = page.row("Glow");
        (row.param, row.source) = ("Hue".into(), None);
        row.name = "Tint".into();
    });
    assert_eq!(everywhere(&db), [("Hue", "Tint")]);
    assert_eq!(names(&db, &b), ["Shine"]);
    assert!(!row(&db, &b, "Glow").shared);
}
#[test]
fn an_out_of_date_page_cannot_unshare_or_delete_what_it_did_not_know() {
    let a = avatar(A, &["Hat", "My/Latched"]);
    let b = avatar(B, &["Hat"]);
    let mut db = Profile::default();
    add(&mut db, &a, "My/Latched", "Mine", false);
    let mut old = Page::open(&db, &a);
    save(&mut db, &b, |page| {
        page.row("Hat").shared = true;
        page.row("Hat").name = "Cap".into();
    });
    save(&mut db, &a, |page| page.row("My/Latched").shared = true);
    old.drop_row("My/Latched");
    old.save(&mut db, &a);
    assert_eq!(everywhere(&db), [("Hat", "Cap"), ("My/Latched", "Mine")]);
    // And the shared name didn't become the avatar's own.
    db.shared.clear();
    assert_eq!(names(&db, &a), ["Hat"]);
    assert!(db.renames.is_empty());
}
#[test]
fn a_page_opened_before_a_control_arrived_cannot_delete_it() {
    let a = avatar(A, &["VF1_Glow:Float", "VF1_Hue:Float"]);
    let b = avatar(B, &["Hat"]);
    let mut db = Profile::default();
    add(&mut db, &a, "VF1_Glow", "Shine", true);
    let (old_a, old_b) = (Page::open(&db, &a), Page::open(&db, &b));
    let b = avatar(B, &["Hat", "VF5_Glow:Float"]);
    old_b.save(&mut db, &b);
    assert_eq!(everywhere(&db), [("VF1_Glow", "Shine")]);
    assert_eq!(names(&db, &b), ["Hat", "Shine"]);
    // The same for one of the avatar's own.
    add(&mut db, &a, "VF1_Hue", "Tint", false);
    old_a.save(&mut db, &a);
    assert_eq!(names(&db, &a), ["Shine", "Tint"]);
}
#[test]
fn a_toggle_and_a_slider_of_the_same_name_are_shared_apart() {
    let (a, b) = (avatar(A, &["VF1_Glow"]), avatar(B, &["VF2_Glow:Float"]));
    let mut db = Profile::default();
    save(&mut db, &a, |page| page.row("VF1_Glow").shared = true);
    add(&mut db, &b, "VF2_Glow", "Shine", true);
    let both = [("VF1_Glow", "Glow"), ("VF2_Glow", "Shine")];
    assert_eq!(everywhere(&db), both);
    save(&mut db, &a, |page| {
        page.row("VF1_Glow").also = vec!["lamp".into()];
    });
    assert_eq!(everywhere(&db), both);
    assert_eq!(names(&db, &b), ["Shine"]);
    assert_eq!(row(&db, &a, "VF1_Glow").also, ["lamp"]);
}
fn twins(db: &mut Profile, a: &Avatar) {
    save(db, a, |page| {
        page.add("VF1_Glow", "One", true);
        page.add("VF2_Glow", "Two", true);
    });
}
#[test]
fn an_avatar_with_one_of_two_shared_controls_keeps_both() {
    let a = avatar(A, &["VF1_Glow:Float", "VF2_Glow:Float"]);
    let b = avatar(B, &["VF1_Glow:Float"]);
    let mut db = Profile::default();
    twins(&mut db, &a);
    assert_eq!(names(&db, &b), ["One"]);
    save(&mut db, &b, |_| {});
    assert_eq!(everywhere(&db), [("VF1_Glow", "One"), ("VF2_Glow", "Two")]);
    // Editing it under another tag keeps the name other avatars know it by.
    let b = avatar(B, &["VF9_Glow:Float"]);
    save(&mut db, &b, |page| {
        page.row("VF9_Glow").name = "Lamp".into();
    });
    assert_eq!(everywhere(&db), [("VF1_Glow", "Lamp"), ("VF2_Glow", "Two")]);
}
#[test]
fn deleting_one_shared_control_keeps_its_twins_original() {
    let both = ["VF1_Glow:Float", "VF2_Glow:Float"];
    let (a, b) = (avatar(A, &both), avatar(B, &both));
    let mut db = Profile::default();
    twins(&mut db, &a);
    save(&mut db, &b, |page| page.delete("VF1_Glow"));
    save(&mut db, &b, |page| page.row("VF2_Glow").shared = false);
    assert_eq!(names(&db, &a), ["Two"]);
}
#[test]
fn deleted_then_added_again_does_not_bring_the_shared_one_back() {
    let (a, b) = (avatar(A, &["My/Latched"]), avatar(B, &["My/Latched"]));
    let mut db = Profile::default();
    add(&mut db, &a, "My/Latched", "Shine", true);
    save(&mut db, &a, |page| {
        page.delete("My/Latched");
        page.add("My/Latched", "Mine", false);
    });
    assert_eq!(names(&db, &a), ["Mine"]);
    assert_eq!(names(&db, &b), NONE);
}
#[test]
fn an_added_control_stays_added_when_changed_where_it_is_listed() {
    let a = avatar(A, &["Glow:Float"]);
    let b = avatar(B, &["Radial/Glow:Float"]);
    let mut db = Profile::default();
    add(&mut db, &a, "Glow", "Glow", true);
    let glow = row(&db, &b, "Radial/Glow");
    assert!(glow.shared && !glow.custom);
    save(&mut db, &b, |page| {
        page.row("Radial/Glow").also = vec!["lamp".into()];
    });
    assert!(db.shared[0].custom);
    assert_eq!(row(&db, &a, "Glow").also, ["lamp"]);
}
#[test]
fn a_shared_extra_that_is_this_avatars_main_one_is_kept() {
    let a = avatar(A, &["VF1_My/Latched", "VF2_My/Latched"]);
    let b = avatar(B, &["VF2_My/Latched"]);
    let mut db = Profile::default();
    save(&mut db, &a, |page| {
        page.add("VF1_My/Latched", "Shine", true).extra = vec!["VF2_My/Latched".into()];
    });
    save(&mut db, &b, |page| {
        page.row("VF2_My/Latched").also = vec!["lamp".into()];
    });
    assert_eq!(row(&db, &a, "VF1_My/Latched").extra, ["VF2_My/Latched"]);
}
#[test]
fn many_extras_are_all_kept_and_followed() {
    let on = |tag: &str| {
        let bits = (0..45).map(|n| format!("{tag}Bit{n}"));
        let all: Vec<String> = std::iter::once(format!("{tag}Hat")).chain(bits).collect();
        avatar(A, &all.iter().map(String::as_str).collect::<Vec<_>>())
    };
    let mut db = Profile::default();
    save(&mut db, &on("VF1_"), |page| {
        page.row("VF1_Hat").extra = (0..45).map(|n| format!("VF1_Bit{n}")).collect();
    });
    let a = on("VF_a1b2c3d4_");
    save(&mut db, &a, |_| {});
    let view = editor(&a, &db);
    assert_eq!(row(&db, &a, "VF_a1b2c3d4_Hat").extra.len(), 45);
    let step = json!([{"param": "VF_a1b2c3d4_Hat", "value": true}]);
    let sent = changes(&view, &read::<Vec<_>>(step), &HashMap::new()).unwrap();
    assert_eq!(sent.len(), 46);
}

#[test]
fn new_tags_keep_your_names_and_presets() {
    // Long, short, and with spare copies that wrap the original.
    for next in [
        vec!["VF_a1b2c3d4_Hat"],
        vec!["VF9_Hat"],
        vec!["VF12_VF9_Hat", "VF9_Hat"],
    ] {
        for first in ["VF1_Hat", "VF_aaaaaaaa_Hat"] {
            let a = avatar(A, &[first]);
            let mut db = Profile::default();
            save(&mut db, &a, |page| {
                page.row(first).name = "Sweet".into();
                page.row(first).also = vec!["treat".into()];
                page.preset("snack", false, first, json!(true));
                page.preset("dinner", true, first, json!(true));
            });
            db.renames.clear();
            let a = avatar(A, &next);
            let here = next.last().unwrap();
            for _ in 0..2 {
                assert_eq!(names(&db, &a), ["Sweet"], "{first} {next:?}");
                assert_eq!(row(&db, &a, here).also, ["treat"]);
                assert_eq!(steps(&db, &a), [*here, *here]);
                save(&mut db, &a, |_| {});
            }
        }
    }
}
#[test]
fn an_unclear_new_tag_moves_nothing_and_loses_nothing() {
    let first = avatar(A, &["VF1_Pocket", "VF1_Anklet"]);
    let mut db = Profile::default();
    save(&mut db, &first, |page| {
        page.row("VF1_Pocket").also = vec!["slot".into()];
        page.preset("dock", false, "VF1_Pocket", json!(true));
    });
    let two = avatar(A, &["VF5_Pocket", "VF6_Pocket", "VF5_Anklet"]);
    assert_eq!(row(&db, &two, "VF5_Pocket").also, NONE);
    assert_eq!(row(&db, &two, "VF6_Pocket").also, NONE);
    assert_eq!(steps(&db, &two), NONE);
    save(&mut db, &two, |_| {});
    // The way back finds it.
    assert_eq!(row(&db, &first, "VF1_Pocket").also, ["slot"]);
    assert_eq!(steps(&db, &first), ["VF1_Pocket"]);
}
#[test]
fn two_old_names_for_one_place_do_not_depend_on_their_order() {
    let a = avatar(A, &["VF1_Glow:Float", "VF2_Glow:Float"]);
    let next = avatar(A, &["VF9_Glow:Float"]);
    // An avatar's own: neither, as it can't be known.
    for reversed in [false, true] {
        let mut db = Profile::default();
        save(&mut db, &a, |page| {
            page.add("VF1_Glow", "One", false);
            page.add("VF2_Glow", "Two", false);
            if reversed {
                page.view.controls.reverse();
                page.actions.dragged = true;
            }
        });
        assert_eq!(names(&db, &next), NONE);
        save(&mut db, &next, |_| {});
        assert_eq!(names(&db, &a).len(), 2);
    }
    // For all avatars: the first by its name.
    for reversed in [false, true] {
        let mut db = Profile::default();
        twins(&mut db, &a);
        if reversed {
            db.shared.reverse();
        }
        db.setups.clear();
        assert_eq!(names(&db, &next), ["One"]);
    }
}
#[test]
fn saving_an_out_of_date_page_after_a_reupload_loses_nothing() {
    let a = avatar(
        A,
        &["Hat", "VF1_Board/Toggle", "VF1_Glow:Float", "VF1_Hue:Float"],
    );
    let mut db = Profile::default();
    add(&mut db, &a, "VF1_Glow", "Shine", true);
    add(&mut db, &a, "VF1_Hue", "Tint", false);
    save(&mut db, &a, |page| {
        page.preset("work", false, "VF1_Board/Toggle", json!(true));
    });
    let mut old = Page::open(&db, &a);
    old.row("Hat").also = vec!["cap".into()];
    old.row("VF1_Hue").also = vec!["paint".into()];
    let a = avatar(
        A,
        &["Hat", "VF2_Board/Toggle", "VF2_Glow:Float", "VF2_Hue:Float"],
    );
    old.save(&mut db, &a);
    assert_eq!(everywhere(&db), [("VF1_Glow", "Shine")]);
    assert_eq!(steps(&db, &a), ["VF2_Board/Toggle"]);
    let mut all = names(&db, &a);
    all.sort();
    assert_eq!(all, ["Board", "Hat", "Shine", "Tint"]);
    assert_eq!(row(&db, &a, "Hat").also, ["cap"]);
    assert_eq!(row(&db, &a, "VF2_Hue").also, ["paint"]);
}
#[test]
fn a_shared_setting_finds_its_control_by_name() {
    let a = avatar(A, &["Toggle/HAT Menu/Glasses"]);
    let b = avatar(B, &["Toggle/ACC Menu/Glasses"]);
    let mut db = Profile::default();
    save(&mut db, &a, |page| {
        let row = page.row("Toggle/HAT Menu/Glasses");
        (row.shared, row.also) = (true, vec!["specs".into()]);
    });
    let there = row(&db, &b, "Toggle/ACC Menu/Glasses");
    assert!(there.shared);
    assert_eq!(there.also, ["specs"]);
    // In its own menu, not the other avatar's.
    let plain = editor(&b, &Profile::default());
    assert_eq!(there.menu, plain.controls[0].menu);
    save(&mut db, &b, |_| {});
    assert_eq!(everywhere(&db), [("Toggle/HAT Menu/Glasses", "Glasses")]);
}
#[test]
fn an_added_control_finds_its_parameter_before_a_look_alike() {
    let a = avatar(A, &["VF1_Glow:Float"]);
    let b = avatar(B, &["VF2_Glow:Float", "Radial/FUR Menu/Shine:Float"]);
    let mut db = Profile::default();
    add(&mut db, &a, "VF1_Glow", "Shine", true);
    assert!(row(&db, &b, "VF2_Glow").shared);
    assert!(!row(&db, &b, "Radial/FUR Menu/Shine").shared);
}
#[test]
fn an_unclear_replacement_is_left_alone() {
    let a = avatar(A, &["VF1_Pocket", "VF1_Glow:Float"]);
    let mut db = Profile::default();
    save(&mut db, &a, |page| {
        page.row("VF1_Pocket").shared = true;
        page.row("VF1_Pocket").also = vec!["slot".into()];
        page.add("VF1_Glow", "Shine", true);
        page.preset("dock", true, "VF1_Pocket", json!(true));
    });
    let mut twins = ["VF_aaaaaaaa_Pocket", "VF_bbbbbbbb_Pocket"];
    for _ in 0..2 {
        let glows = [
            "VF_aaaaaaaa_Glow:Float",
            "VF_bbbbbbbb_Glow:Float",
            "Radial/FUR Menu/Shine:Float",
        ];
        let b = avatar(B, &[&twins[..], &glows[..]].concat());
        assert!(editor(&b, &db).controls.iter().all(|c| !c.shared));
        assert_eq!(steps(&db, &b), NONE);
        twins.reverse();
    }
}
#[test]
fn left_is_never_taken_for_right() {
    for (mine, theirs) in [
        ("VF1_Left/PhysBones", "VF9_Right/PhysBones"),
        ("Old/GloveL", "New/GloveR"),
        ("Old/Glove_L", "New/Glove_R"),
    ] {
        let (a, b) = (avatar(A, &[mine]), avatar(B, &[theirs]));
        let rows = json!([{"param": theirs, "name": "Mitt"}]);
        let mut db: Profile = read(json!({"setups": {B: {"controls": rows}}}));
        save(&mut db, &a, |page| {
            let row = page.row(mine);
            (row.shared, row.name) = (true, "Mitt".into());
            page.preset("bounce", true, mine, json!(true));
        });
        assert!(!row(&db, &b, theirs).shared, "{mine}");
        assert_eq!(steps(&db, &b), NONE, "{mine}");
    }
}
#[test]
fn two_steps_that_fit_one_control_do_not_conflict() {
    let b = avatar(B, &["Toggle/Hat"]);
    let mut db: Profile = read(
        json!({"presets": [{"name": "dress", "global": true, "steps": [
        {"param": "Old/Hat", "value": true, "name": "Hat"},
        {"param": "Older/Hat", "value": false, "name": "Hat"}]}]}),
    );
    let view = editor(&b, &db);
    assert_eq!(view.presets[0].steps.len(), 1);
    assert_eq!(view.presets[0].elsewhere[0].param, "Older/Hat");
    assert!(changes(&view, &view.presets[0].steps, &HashMap::new()).is_ok());
    save(&mut db, &b, |_| {});
    let kept: Vec<_> = db.presets[0].steps.iter().map(|s| &s.param).collect();
    assert_eq!(kept, ["Old/Hat", "Older/Hat"]);
}
#[test]
fn saving_one_avatar_never_moves_another_avatars_global_step() {
    let a = avatar(A, &["VF1_Glow:Float", "VF2_Glow:Float"]);
    let b = avatar(B, &["VF2_Glow:Float", "Hat"]);
    let mut db = Profile::default();
    save(&mut db, &a, |page| {
        page.add("VF1_Glow", "Eye Glow", false);
        page.add("VF2_Glow", "Tail Glow", false);
        page.preset("night", true, "VF1_Glow", json!(1.0));
    });
    save(&mut db, &b, |_| {});
    let kept: Vec<_> = db.presets[0].steps.iter().map(|s| &s.param).collect();
    assert_eq!(kept, ["VF1_Glow"]);
}
#[test]
fn setting_the_original_parameter_keeps_both_choices() {
    let a = avatar(A, &["VF1_Hat"]);
    let b = avatar(B, &["VF1_Hat", "VF2_Hat"]);
    let mut db = Profile::default();
    save(&mut db, &a, |page| {
        page.preset("x", true, "VF1_Hat", json!(true));
    });
    save(&mut db, &b, |page| {
        // As when the avatar only had VF2_Hat before.
        page.view.presets[0].steps = read(json!([
            {"param": "VF2_Hat", "source": "VF1_Hat", "value": true},
            {"param": "VF1_Hat", "value": false}]));
    });
    let kept = db.presets[0].steps.iter();
    let kept: Vec<_> = kept.map(|s| (s.param.as_str(), s.value == true)).collect();
    assert_eq!(kept, [("VF2_Hat", true), ("VF1_Hat", false)]);
}

#[test]
fn an_out_of_date_page_does_not_invent_a_rename() {
    let a = avatar(A, &["VF1_Rainbow/Glow"]);
    let mut db = Profile::default();
    let old = Page::open(&db, &a);
    let a = avatar(A, &["VF1_Rainbow/Glow", "VF1_Desk/Glow"]);
    old.save(&mut db, &a);
    assert!(db.renames.is_empty());
    assert_eq!(row(&db, &a, "VF1_Rainbow/Glow").name, "Rainbow Glow");
}
#[test]
fn old_saves_get_the_new_names_but_keep_what_you_typed() {
    let params = [
        "VF1_Rainbow/Toggle",
        "VF1_Board/Toggle",
        "VF1_Tail/Glow",
        "VF1_Ears/Glow",
    ];
    let a = avatar(A, &params);
    let old = ["Toggle", "My Board", "Glow", "Lamp"];
    let rows = params.iter().zip(old);
    let rows: Vec<Value> = rows
        .map(|(param, name)| json!({"param": param, "name": name, "chosen": true}))
        .collect();
    let mut db: Profile = read(json!({"setups": {A: {"controls": rows}}}));
    let names = |db: &Profile| params.map(|param| row(db, &a, param).name);
    let wanted = ["Rainbow", "My Board", "Tail Glow", "Lamp"];
    assert_eq!(names(&db), wanted);
    save(&mut db, &a, |_| {});
    assert_eq!(names(&db), wanted);
    // Typing the old name is a choice.
    save(&mut db, &a, |page| {
        page.row("VF1_Rainbow/Toggle").name = "Toggle".into();
    });
    assert_eq!(names(&db)[0], "Toggle");
}
#[test]
fn names_shared_by_the_last_version_stay_automatic() {
    let entry = json!({"param": "VF1_Board/Toggle", "name": "Toggle", "type": "Bool",
        "also": ["notes"], "shared": true});
    let mut db: Profile = read(json!({"shared": [entry]}));
    let a = avatar(A, &["VF2_Board/Toggle"]);
    let board = row(&db, &a, "VF2_Board/Toggle");
    assert_eq!(board.name, "Board");
    assert_eq!(board.also, ["notes"]);
    save(&mut db, &a, |_| {});
    db.menus.insert("Board".into(), "Slate".into());
    assert_eq!(row(&db, &a, "VF2_Board/Toggle").name, "Slate");
}
#[test]
fn a_rename_is_not_carried_between_look_alikes() {
    let b = avatar(B, &["VF_aaaaaaaa_Pocket", "VF_bbbbbbbb_Pocket"]);
    let mut db = Profile::default();
    save(&mut db, &b, |page| {
        page.row("VF_aaaaaaaa_Pocket").name = "Mouth".into();
    });
    assert_eq!(names(&db, &b), ["Mouth", "Pocket 2"]);
    assert!(db.renames.is_empty());
}

#[test]
fn saving_without_dragging_keeps_no_order() {
    let a = avatar(A, &["Hat", "Coat"]);
    let mut db = Profile::default();
    save(&mut db, &a, |page| {
        page.preset("all", true, "Hat", json!(true));
        page.preset("mine", false, "Hat", json!(true));
    });
    let setup = &db.setups[A];
    assert_eq!((&setup.order, &setup.slots), (&None, &None));
    assert_eq!(editor(&a, &db).presets[0].name, "mine");
    save(&mut db, &a, |page| {
        page.view.presets.reverse();
        page.actions.presets_dragged = true;
    });
    save(&mut db, &a, |_| {});
    assert_eq!(editor(&a, &db).presets[0].name, "all");
}
#[test]
fn a_dragged_order_stays_through_saves_uploads_and_missing_toggles() {
    let a = avatar(A, &["VF1_Socks", "VF1_Coat", "VF1_Hat"]);
    let mut db = Profile::default();
    save(&mut db, &a, |page| {
        page.view.controls.reverse();
        page.actions.dragged = true;
    });
    save(&mut db, &a, |_| {});
    assert_eq!(names(&db, &a), ["Hat", "Coat", "Socks"]);
    // New things go after.
    let more = avatar(A, &["VF7_Anklet", "VF7_Socks", "VF7_Coat", "VF7_Hat"]);
    assert_eq!(names(&db, &more), ["Hat", "Coat", "Socks", "Anklet"]);
    // One that is gone for a while keeps its place.
    let less = avatar(A, &["VF8_Socks", "VF8_Hat"]);
    save(&mut db, &less, |_| {});
    let a = avatar(A, &["VF9_Socks", "VF9_Coat", "VF9_Hat"]);
    assert_eq!(names(&db, &a), ["Hat", "Coat", "Socks"]);
}
#[test]
fn an_order_never_changes_what_a_shared_setting_lands_on() {
    let a = avatar(A, &["Head/Glasses"]);
    let b = avatar(B, &["Toggle/ACC Menu/Glasses", "Toggle/TOP Menu/Dress"]);
    let mut db = Profile::default();
    save(&mut db, &a, |page| page.row("Head/Glasses").shared = true);
    let shared = |db: &Profile| {
        let rows = editor(&b, db).controls.into_iter();
        let mut rows: Vec<_> = rows.map(|c| (c.param, c.shared)).collect();
        rows.sort();
        rows
    };
    let before = shared(&db);
    assert!(before[0].1);
    save(&mut db, &b, |page| {
        page.view.controls.reverse();
        page.actions.dragged = true;
    });
    assert_eq!(shared(&db), before);
    assert_eq!(names(&db, &b), ["Dress", "Glasses"]);
}

/// Profiles that this program saved before an avatar kept its own settings below shared ones.
#[test]
fn a_profile_from_an_earlier_version_loses_nothing() {
    let a = avatar(
        A,
        &[
            "VF1_Hat",
            "VF1_Coat",
            "VF_a1b2c3d4_Pocket",
            "VF1_Glow:Float",
        ],
    );
    let mut db: Profile = read(json!({
        "renames": {"Hat": "Cap", "a1b2c3d4_Pocket": "Slot"},
        "shared": [
            {"param": "VF1_Glow", "name": "Shine", "type": "Float", "custom": true,
                "shared": true, "auto": false},
            {"param": "VF3_Coat", "name": "Jacket", "type": "Bool", "shared": true,
                "auto": false}],
        "setups": {A: {"slots": [],
            "order": ["VF1_Glow", "VF1_Coat", "VF1_Hat", "VF_a1b2c3d4_Pocket"],
            "controls": [
                {"param": "VF1_Hat", "name": "Cap", "auto": false, "also": ["lid"]},
                {"param": "VF_zzzzzzzz_Anklet", "name": "Band", "auto": false}]}}}));
    for _ in 0..2 {
        assert_eq!(names(&db, &a), ["Shine", "Jacket", "Cap", "Slot"]);
        assert_eq!(
            everywhere(&db),
            [("VF1_Glow", "Shine"), ("VF3_Coat", "Jacket")]
        );
        assert_eq!(db.renames.len(), 2);
        assert!(db.setups[A].controls.iter().any(|c| c.name == "Band"));
        save(&mut db, &a, |_| {});
    }
    // Back to its own name, also where the older key is.
    save(&mut db, &a, |page| {
        page.row("VF_a1b2c3d4_Pocket").name = "Pocket".into();
    });
    assert_eq!(names(&db, &a)[3], "Pocket");
}
#[test]
fn saving_unchanged_pages_changes_nothing() {
    let a = avatar(
        A,
        &["VF1_Hat", "VF1_Tail/Glow", "VF1_Ears/Glow", "VF1_Hue:Float"],
    );
    let b = avatar(
        B,
        &["VF12_VF2_Hat", "VF2_Hat", "VF2_Tail/Glow", "VF2_Hue:Float"],
    );
    let mut db = Profile::default();
    save(&mut db, &a, |page| {
        page.row("VF1_Hat").shared = true;
        page.add("VF1_Hue", "Tint", true);
        page.preset("party", true, "VF1_Tail/Glow", json!(true));
    });
    for avatar in [&a, &b] {
        save(&mut db, avatar, |_| {});
    }
    let before = json!(db);
    for avatar in [&b, &a, &b, &a] {
        assert_eq!(steps(&db, avatar).len(), 1);
        save(&mut db, avatar, |_| {});
    }
    assert_eq!(json!(db), before);
}
