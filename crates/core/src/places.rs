//! Where saved controls are on an avatar. VRCFury gives parameters another tag on each upload, and
//! what is saved for all avatars also has to find its control on avatars that call it differently.

use crate::{
    model::{Kind, Parameter},
    names::{clean, clean_path, filler, untag},
    text::{TENS, UNITS, normalize},
};
use indexmap::IndexMap;
use regex::Regex;
use std::{
    cell::OnceCell,
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

/// The parameter without the tag VRCFury gives it on each upload.
pub fn key_of(param: &str) -> String {
    static TAG: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^(?i-u:VF[0-9]+_|VF_[a-z0-9]{8}_)+").unwrap());
    TAG.replace(param, "").into_owned()
}
/// VRCFury's spare copies wrap the original's name: `VF34_VF12_Hat`. The original, or None when
/// these are not all copies of one thing.
fn original<'a, T: Copy>(same: &[T], name: impl Fn(T) -> &'a str) -> Option<T> {
    let first = same.iter().copied().min_by_key(|&one| name(one).len())?;
    let all = same.iter().all(|&one| name(one).ends_with(name(first)));
    all.then_some(first)
}

/// Finds an avatar's parameters by the names they were saved under.
pub(crate) struct Params<'a> {
    by_name: HashMap<&'a str, &'a Parameter>,
    by_key: HashMap<String, Vec<&'a Parameter>>,
}
impl<'a> Params<'a> {
    pub fn new(params: &'a [Parameter]) -> Self {
        let mut by_key: HashMap<String, Vec<&Parameter>> = HashMap::new();
        for p in params {
            by_key.entry(key_of(&p.param)).or_default().push(p);
        }
        Params {
            by_name: params.iter().map(|p| (p.param.as_str(), p)).collect(),
            by_key,
        }
    }
    pub fn get(&self, name: &str) -> Option<&'a Parameter> {
        self.by_name.get(name).copied()
    }
    /// The parameter as it is or under another tag. None when it could be more than one.
    pub fn find(&self, name: &str) -> Option<&'a Parameter> {
        self.get(name).or_else(|| {
            let same = self.by_key.get(&key_of(name))?;
            original(same, |p| p.param.as_str())
        })
    }
    /// The same for the names in one list of an avatar's own. A tag only counts as changed when one
    /// saved name can have gone to one place.
    pub fn moved<'n>(
        &self,
        names: impl IntoIterator<Item = &'n str>,
    ) -> HashMap<&'n str, &'a Parameter> {
        let names: HashSet<&str> = names.into_iter().collect();
        let mut gone: HashMap<String, Vec<&str>> = HashMap::new();
        let mut found = HashMap::new();
        for name in &names {
            match self.get(name) {
                Some(p) => {
                    found.insert(*name, p);
                }
                None => gone.entry(key_of(name)).or_default().push(name),
            }
        }
        for (key, old) in gone {
            let [name] = old[..] else { continue };
            let same = self.by_key.get(&key).into_iter().flatten().copied();
            let free: Vec<_> = same.filter(|p| !names.contains(p.param.as_str())).collect();
            if let Some(p) = original(&free, |p| p.param.as_str()) {
                found.insert(name, p);
            }
        }
        found
    }
}

/// Something of an avatar that a row saved for all avatars can be for.
#[derive(Clone, Copy)]
pub(crate) struct Place<'a> {
    pub param: &'a str,
    pub kind: Kind,
    /// Empty when it isn't listed.
    pub name: &'a str,
    pub menu: &'a str,
    /// Whether it is one of the avatar's controls. The rest are bare parameters.
    pub listed: bool,
    /// Whether it may be found by name too.
    pub named: bool,
}

/// "left" and "right", when a parameter says so anywhere in its path.
fn sides(param: &str) -> (bool, bool) {
    let said = normalize(&clean_path(param));
    let has = |side| said.split(' ').any(|word| word == side);
    (has("left"), has("right"))
}
/// Whether both are for a side, and not for the same one.
fn opposite(a: &str, b: &str) -> bool {
    let (a, b, none) = (sides(a), sides(b), (false, false));
    a != none && b != none && a != b
}
/// False for "toggle", "enable two" and the like, which could be anything.
fn meaningful(said: &str) -> bool {
    let number = |word: &str| word == "hundred" || UNITS.contains(&word) || TENS.contains(&word);
    let mut parts: Vec<&str> = said.split(' ').filter(|word| !word.is_empty()).collect();
    while parts.len() > 1 && parts.last().is_some_and(|word| number(word)) {
        parts.pop();
    }
    !parts.is_empty() && !filler(&parts.join(" "))
}
/// The menu a parameter sits in, as spoken: "VF1_TOP Menu/Dress" is in "top".
fn parent(param: &str) -> String {
    let key = untag(&key_of(param));
    let Some(menu) = key.rsplit('/').nth(1) else {
        return String::new();
    };
    let said = normalize(&clean(menu));
    said.strip_suffix(" menu").unwrap_or(&said).to_owned()
}
fn leaf(menu: &str) -> String {
    normalize(menu.rsplit('›').next().unwrap_or_default())
}
/// How a parameter's own name is said.
fn spoken(param: &str) -> String {
    normalize(&clean(&key_of(param)))
}
/// A saved name, with what doesn't depend on the place it is compared with.
struct Wanted<'a> {
    param: &'a str,
    said: String,
    /// What its parameter is called.
    last: String,
    /// The menu in front of that, when it is what told two things apart.
    menu: Option<String>,
}
impl<'a> Wanted<'a> {
    fn new(param: &'a str, name: &str, menus: &IndexMap<String, String>) -> Self {
        let (said, last) = (normalize(name), spoken(param));
        let before = said.strip_suffix(&last).filter(|_| !last.is_empty());
        let menu = before
            .and_then(|rest| rest.strip_suffix(' '))
            .filter(|menu| {
                let parent = parent(param);
                let renamed =
                    |(old, new): (&String, &String)| leaf(old) == parent && leaf(new) == *menu;
                !parent.is_empty() && (*menu == parent || menus.iter().any(renamed))
            });
        Wanted {
            param,
            menu: menu.map(str::to_owned),
            said,
            last,
        }
    }
    /// Whether it is this place's name. Never across left and right. `there` is what the place's
    /// parameter is called.
    fn is(&self, place: &Place, there: &str) -> bool {
        let here = if place.listed {
            normalize(place.name)
        } else {
            there.to_owned()
        };
        let same = match &self.menu {
            Some(menu) => here == self.said || there == self.last && leaf(place.menu) == *menu,
            None => [&self.said, &self.last]
                .iter()
                .any(|word| (**word == here || *word == there) && meaningful(word)),
        };
        same && !opposite(self.param, place.param)
    }
}

/// Where rows saved for all avatars are on one avatar, by their position among the places. The same
/// parameter comes first, then the same one under another tag, then the only control with the same
/// name. Nothing is used twice, and what could be more than one thing is nothing. The order of the
/// places makes no difference.
pub(crate) fn land(
    saved: &[(&str, &str)],
    places: &[Place],
    fits: impl Fn(usize, &Place) -> bool,
    menus: &IndexMap<String, String>,
) -> Vec<Option<usize>> {
    let mut found = vec![None; saved.len()];
    let mut taken = vec![false; places.len()];
    let by_name: HashMap<&str, usize> = places
        .iter()
        .enumerate()
        .map(|(at, p)| (p.param, at))
        .collect();
    let mut by_key: HashMap<String, Vec<usize>> = HashMap::new();
    for (at, p) in places.iter().enumerate() {
        by_key.entry(key_of(p.param)).or_default().push(at);
    }
    let mut rest = Vec::new();
    for (i, (param, _)) in saved.iter().enumerate() {
        match by_name.get(param) {
            Some(&at) if !taken[at] && fits(i, &places[at]) => {
                found[i] = Some(at);
                taken[at] = true;
            }
            _ => rest.push(i),
        }
    }
    // In a fixed order, so saving a list in another order can't change who gets what.
    rest.sort_by_key(|&i| saved[i].0);
    rest.retain(|&i| {
        let same = by_key
            .get(&key_of(saved[i].0))
            .into_iter()
            .flatten()
            .copied();
        let same: Vec<usize> = same.filter(|&at| fits(i, &places[at])).collect();
        let listed: Vec<usize> = same
            .iter()
            .copied()
            .filter(|&at| places[at].listed)
            .collect();
        let one = match listed[..] {
            [] if same.is_empty() => return true,
            [] => original(&same, |at| places[at].param),
            [one] => Some(one),
            _ => None,
        };
        // Guessing by name would be worse still when it could be several.
        let Some(at) = one else { return false };
        if taken[at] {
            return true;
        }
        found[i] = Some(at);
        taken[at] = true;
        false
    });
    if rest.is_empty() {
        return found;
    }
    // An avatar can have thousands of parameters, so each is read once, and only when needed.
    let called: Vec<OnceCell<String>> = vec![OnceCell::new(); places.len()];
    for listed in [true, false] {
        rest.retain(|&i| {
            let wanted = Wanted::new(saved[i].0, saved[i].1, menus);
            let mut same = places.iter().enumerate().filter(|(at, p)| {
                p.listed == listed
                    && p.named
                    && !taken[*at]
                    && fits(i, p)
                    && wanted.is(p, called[*at].get_or_init(|| spoken(p.param)))
            });
            let (Some((at, _)), None) = (same.next(), same.next()) else {
                return true;
            };
            found[i] = Some(at);
            taken[at] = true;
            false
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Other;

    fn params(names: &[&str]) -> Vec<Parameter> {
        let made = names.iter().enumerate().map(|(index, name)| Parameter {
            param: (*name).into(),
            key: key_of(name),
            index,
            kind: Kind::Bool,
            address: format!("/avatar/parameters/{name}"),
            label: String::new(),
            other: Other::new(),
        });
        made.collect()
    }
    fn moved(saved: &[&str], here: &[&str]) -> Vec<(String, String)> {
        let here = params(here);
        let found = Params::new(&here).moved(saved.iter().copied());
        let mut found: Vec<_> = found
            .into_iter()
            .map(|(name, p)| (name.to_owned(), p.param.clone()))
            .collect();
        found.sort();
        found
    }
    fn landed(saved: &[(&str, &str)], places: &[(&str, &str)]) -> Vec<Option<usize>> {
        let places: Vec<Place> = places
            .iter()
            .map(|(param, name)| Place {
                param,
                kind: Kind::Bool,
                name,
                menu: "",
                listed: true,
                named: true,
            })
            .collect();
        land(saved, &places, |_, _| true, &IndexMap::new())
    }

    #[test]
    fn keys_have_no_tags() {
        for (param, key) in [
            ("VF12_Hat", "Hat"),
            ("VF34_vf12_Feet/Hat", "Feet/Hat"),
            ("VF_a1b2c3d4_Hat", "Hat"),
            ("VF12_VF_a1b2c3d4_Hat", "Hat"),
            // Without a number or a code it isn't a tag.
            ("VF_Hat", "VF_Hat"),
            ("VF１_Hat", "VF１_Hat"),
            ("MyVF1_Hat", "MyVF1_Hat"),
        ] {
            assert_eq!(key_of(param), key);
        }
    }
    #[test]
    fn a_new_tag_is_only_followed_when_it_is_clear() {
        let to = |a: &str, b: &str| vec![(a.to_owned(), b.to_owned())];
        for (saved, here, wanted) in [
            (vec!["VF1_Hat"], vec!["VF2_Hat"], to("VF1_Hat", "VF2_Hat")),
            (
                vec!["VF_aaaaaaaa_Hat"],
                vec!["VF_bbbbbbbb_Hat"],
                to("VF_aaaaaaaa_Hat", "VF_bbbbbbbb_Hat"),
            ),
            // Spare copies wrap the original.
            (
                vec!["VF1_Hat"],
                vec!["VF9_VF2_Hat", "VF2_Hat"],
                to("VF1_Hat", "VF2_Hat"),
            ),
            (vec!["VF1_Pocket"], vec!["VF2_Pocket", "VF3_Pocket"], vec![]),
            (vec!["VF1_Pocket"], vec!["VF3_Pocket", "VF2_Pocket"], vec![]),
            (vec!["VF1_Pocket", "VF2_Pocket"], vec!["VF3_Pocket"], vec![]),
        ] {
            assert_eq!(moved(&saved, &here), wanted, "{saved:?} {here:?}");
        }
        // The one that is still there is not up for grabs.
        assert_eq!(
            moved(&["VF1_Hat", "VF2_Hat"], &["VF1_Hat"]),
            to("VF1_Hat", "VF1_Hat")
        );
    }
    #[test]
    fn the_same_parameter_wins_and_nothing_is_used_twice() {
        let saved = [("VF1_Glow", "Two"), ("VF2_Glow", "One")];
        assert_eq!(landed(&saved, &[("VF2_Glow", "Glow")]), [None, Some(0)]);
        assert_eq!(landed(&saved, &[("VF9_Glow", "Glow")]), [Some(0), None]);
        // Also not by its name.
        let saved = [("Old/Hat", "Hat"), ("Older/Hat", "Hat")];
        assert_eq!(landed(&saved, &[("New/Hat", "Hat")]), [Some(0), None]);
        let twins = [("VF5_Pocket", "Pocket"), ("VF6_Pocket", "Pocket 2")];
        assert_eq!(landed(&[("VF1_Pocket", "Pocket")], &twins), [None]);
    }
    #[test]
    fn the_order_of_saved_rows_makes_no_difference() {
        let places = [("A/Hat", "Gown"), ("A/Shoes", "Shoes")];
        let mut saved = [("B/Shoes", "Gown"), ("B/Hat", "Hat")];
        let one = landed(&saved, &places);
        saved.reverse();
        let mut two = landed(&saved, &places);
        two.reverse();
        assert_eq!(one, two);
    }
    #[test]
    fn a_name_is_never_matched_across_left_and_right() {
        for (saved, here) in [
            ("Old/GloveL", "New/GloveR"),
            ("Old/Glove_L", "New/Glove_R"),
            ("Old/GloveLeft", "New/GloveR"),
            ("Left/Glove", "Right/Glove"),
        ] {
            assert_eq!(landed(&[(saved, "Mitt")], &[(here, "Mitt")]), [None]);
        }
        for here in ["New/GloveL", "New/GloveLeft", "New/Mitten"] {
            let found = landed(&[("Old/GloveL", "Mitt")], &[(here, "Mitt")]);
            assert_eq!(found, [Some(0)], "{here}");
        }
    }
    #[test]
    fn filler_words_match_nothing() {
        for name in ["Toggle", "Enable 2", "Slider"] {
            let found = landed(&[("Board/Toggle", name)], &[("Desk/Toggle", name)]);
            assert_eq!(found, [None], "{name}");
        }
    }
    #[test]
    fn the_menu_that_told_two_things_apart_has_to_be_the_same() {
        let place = |param, name, menu| Place {
            param,
            kind: Kind::Bool,
            name,
            menu,
            listed: true,
            named: true,
        };
        let menus = [("Tail".to_owned(), "Back".to_owned())].into();
        let saved = [("Tail/Ribbon", "Back Ribbon")];
        let at = |p| land(&saved, &[p], |_, _| true, &menus)[0];
        assert_eq!(at(place("Rear/Ribbon", "Ribbon", "Back")), Some(0));
        assert_eq!(at(place("Head/Ribbon", "Ribbon", "Head")), None);
    }
}
