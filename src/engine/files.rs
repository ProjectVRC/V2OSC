//! The avatars and their setups, and the files and programs they come from.

use super::{Effect, Engine, State, Vrcx, greeting, profile};
use crate::{Result, osc::lock};
use indexmap::IndexSet;
use serde::Serialize;
use std::{collections::HashSet, sync::Arc, time::Duration};
use v2osc_core::{
    actions,
    library::{self, Row},
    model::{Control, Editor, Preset, Profile, SaveActions},
    names, setup,
    share::{self, Merge, SetupFile, Summary},
};

#[derive(Serialize)]
pub struct Saved {
    pub ok: bool,
    pub warning: String,
    pub editor: Editor,
}
#[derive(Debug, PartialEq, Serialize)]
pub struct Renamed {
    pub name: String,
    pub warning: String,
    pub editor: Option<Editor>,
}
#[derive(Serialize)]
pub struct VrcxStatus {
    pub path: Option<String>,
    pub installed: bool,
    pub problem: String,
    /// You chose the file yourself.
    pub chosen: bool,
    pub text: String,
}
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PythonSettings {
    pub setups: usize,
    pub imported_from: String,
}
#[derive(Debug, Serialize)]
pub struct Applied {
    pub summary: Summary,
    pub backup: Option<String>,
    /// It was listening, and stopped.
    pub paused: bool,
}

/// Phrases an import may not take, also not from a group that is switched off right now.
fn reserved(cmd: &str) -> bool {
    const LISTENING: [&str; 6] = [
        "undo",
        "switch back",
        "stop listening",
        "stay awake",
        "stay awake off",
        "say",
    ];
    LISTENING.contains(&cmd) || cmd.starts_with("say ") || actions::lookup(cmd).is_some()
}

impl State {
    fn library(&self) -> Vec<Row> {
        library::rows(
            &self.avatars,
            &self.db,
            &self.vrcx.rows,
            &self.catalog,
            self.vrcxd_allowed(),
        )
    }
    /// Stops listening until you say otherwise.
    fn pause(&mut self) {
        self.effects.push(Effect::Stop);
        self.db().settings.listening = false;
        self.sleep();
    }
}

impl Engine {
    /// Reads VRChat's files again.
    pub fn scan(&self) {
        let _one = lock(&self.scanning);
        let fix = || self.look(|s| s.db.settings.fix_files);
        let result = self.world.scan(&fix);
        self.act(|s| match result {
            Ok(avatars) => s.set_avatars(avatars),
            Err(e) => s.error(&e),
        });
    }
    /// Reads VRCX's database again.
    pub fn database(&self) {
        let (turn, settings, wanted) = self.look(|s| {
            s.vrcx_turn += 1;
            let wanted: HashSet<_> = s.avatars.iter().map(|a| a.id.clone()).collect();
            (s.vrcx_turn, s.db.settings.clone(), wanted)
        });
        let result = self.world.vrcx(&settings, wanted);
        self.act(|s| {
            let found = result.unwrap_or_else(|e| {
                s.error(&e);
                Vrcx::default()
            });
            // A slow read must not bring back what a newer one has replaced.
            if turn == s.vrcx_turn {
                s.vrcx = found;
                s.vrcx_reads += 1;
                *lock(&self.looked.0) = true;
                self.looked.1.notify_all();
            }
        });
    }
    /// VRCX's rows cover only the avatars known when it was read, so a new one needs another read.
    pub fn rescan(&self) {
        let known = self.look(|s| s.avatars.clone());
        self.scan();
        let new = self.look(|s| {
            let is_new = |id: &str| known.iter().all(|k| k.id != id);
            s.db.settings.use_vrcx && s.avatars.iter().any(|a| is_new(&a.id))
        });
        if new {
            self.database();
        }
    }
    pub fn avatars(&self) -> Vec<Row> {
        self.scan();
        self.database();
        self.look(|s| s.library())
    }

    pub fn editor(&self, id: &str) -> Option<Editor> {
        self.look(|s| s.avatar(id).map(|a| setup::editor(a, &s.db)))
    }
    /// The rows of the editor with their automatic names again.
    pub fn defaults(&self, id: &str, controls: Vec<Control>) -> Option<Vec<Control>> {
        let fresh = self.look(|s| s.avatar(id).map(|a| names::defaults(a, &s.db.menus)))?;
        Some(names::reset(controls, fresh))
    }
    pub fn save(
        &self,
        id: &str,
        controls: Vec<Control>,
        presets: Vec<Preset>,
        actions: &SaveActions,
    ) -> Result<Saved> {
        let avatars = self.look(|s| s.avatars.clone());
        let avatar = avatars.iter().find(|a| a.id == id);
        let avatar = avatar.ok_or("Unknown avatar")?;
        let mut editor = Editor::default();
        let with_setup = |db: &Profile| {
            let mut db = db.clone();
            setup::save_setup(&mut db, avatar, controls.clone(), presets.clone(), actions);
            Ok(Some(db))
        };
        self.replace(None, with_setup, |s| editor = setup::editor(avatar, &s.db))?;
        Ok(Saved {
            ok: true,
            warning: String::new(),
            editor,
        })
    }
    /// `menu` is the name it has in the editor. More than one menu of the avatar can be behind it, and
    /// each keeps its new name on other avatars as well.
    pub fn rename_menu(&self, id: &str, menu: &str, name: &str) -> Result<Renamed> {
        let refused = |warning: String, editor| Renamed {
            name: menu.into(),
            warning,
            editor,
        };
        let Some(editor) = self.editor(id) else {
            let unread = "That avatar's file can't be read. Switch to it in VRChat first.";
            return Ok(refused(unread.into(), None));
        };
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        let name: String = name.chars().take(40).collect();
        let name = name.trim();

        let own = editor.controls.iter().filter(|c| !c.custom && !c.removed);
        let own = own.map(|c| {
            let shown = c.menu.as_deref().unwrap_or_default();
            let was = c.menu_was.as_deref().filter(|was| !was.is_empty());
            (shown, was.unwrap_or(shown))
        });
        let behind = own.clone().filter(|(shown, _)| *shown == menu);
        let originals: IndexSet<String> = behind.map(|(_, was)| was.into()).collect();
        let Some(first) = originals.first() else {
            return Ok(refused("This menu cannot be renamed.".into(), Some(editor)));
        };
        if name == "Other" || originals.contains("Other") {
            return Ok(refused("This menu cannot be renamed.".into(), Some(editor)));
        }
        let restore = name.is_empty() || originals.contains(name);
        let mut others = own.filter(|(_, was)| !originals.contains(*was));
        let taken = |shown: &str| shown == name || restore && originals.contains(shown);
        if let Some((shown, _)) = others.find(|(shown, _)| taken(shown)) {
            let warning = format!("This avatar already has a menu called {shown}.");
            return Ok(refused(warning, Some(editor)));
        }
        let new = if restore { "" } else { name };
        self.change(|s| {
            let menus = &mut s.db().menus;
            for key in &originals {
                menus.insert(key.clone(), new.into());
            }
            Ok(())
        })?;
        Ok(Renamed {
            name: if name.is_empty() { first } else { name }.into(),
            warning: String::new(),
            editor: self.editor(id),
        })
    }
    /// "" or why it can't be used.
    pub fn set_voice_name(&self, id: &str, text: &str) -> Result<String> {
        self.change(|s| {
            s.db().aliases.insert(id.into(), text.into());
            let mine = library::aliases(&s.db, id);
            let double = s.avatars.iter().filter(|a| a.id != id).any(|a| {
                let theirs = library::aliases(&s.db, &a.id);
                theirs.iter().any(|name| mine.contains(name))
            });
            Ok(if double { "Duplicate voice name" } else { "" }.into())
        })
    }
    /// Early versions kept voice names in the browser. Those in the profile stay.
    pub fn adopt_aliases(&self, aliases: indexmap::IndexMap<String, String>) -> Result<()> {
        self.change(|s| {
            for (id, names) in aliases.clone() {
                s.db().aliases.entry(id).or_insert(names);
            }
            Ok(())
        })
    }

    pub fn may_show_pictures(&self) -> bool {
        self.lock().db.settings.use_vrcx
    }
    /// Where the avatar's picture is, or None without permission to ask for it.
    pub fn picture_url(&self, id: &str) -> Option<String> {
        self.look(|s| {
            let url = s.vrcx.rows.get(id).map(|row| row.url.clone());
            s.db.settings.use_vrcx.then(|| url.unwrap_or_default())
        })
    }
    /// Waits until VRCX has been looked for once, instead of saying that it isn't there.
    pub fn vrcx_status(&self) -> VrcxStatus {
        let looked = lock(&self.looked.0);
        let long = Duration::from_secs(30);
        drop(self.looked.1.wait_timeout_while(looked, long, |l| !*l));
        self.look(|s| {
            let (vrcx, settings) = (&s.vrcx, &s.db.settings);
            let text = match &vrcx.path {
                Some(path) => format!("VRCX database: {path}"),
                None if !vrcx.installed => {
                    "VRCX wasn't found. If you have it, you can choose its database on the \
                     Permissions page."
                        .into()
                }
                None if settings.use_vrcx => {
                    "VRCX is on this PC, but its database wasn't found. You can choose it on the \
                     Permissions page."
                        .into()
                }
                None => "VRCX is on this PC.".into(),
            };
            VrcxStatus {
                path: vrcx.path.clone(),
                installed: vrcx.installed,
                problem: vrcx.problem.clone(),
                chosen: !settings.vrcx_path.is_empty(),
                text,
            }
        })
    }
    /// "" when saved, None when nothing was chosen, otherwise why the old choice was kept.
    pub fn choose_vrcx(&self, forget: bool) -> Option<String> {
        let _asking = self.ask()?;
        let chosen = if forget {
            Ok(Some(String::new()))
        } else if self.look(|s| s.db.settings.use_vrcx) {
            self.world.choose_vrcx()
        } else {
            Err("Allow V2OSC to use VRCX first.".into())
        };
        let path = match chosen {
            Ok(path) => path?,
            Err(e) => return Some(e),
        };
        let with_path = |db: &Profile| {
            let mut db = db.clone();
            db.settings.vrcx_path.clone_from(&path);
            Ok(Some(db))
        };
        if let Err(e) = self.replace(None, with_path, |_| {}) {
            return Some(e);
        }
        self.database();
        Some(String::new())
    }
    pub fn vrcxd_note(&self) -> String {
        self.look(|s| s.catalog.note(s.vrcxd_allowed(), &s.avatars))
    }
    /// The avatars again once VRCXD has something new. Nothing else waits for this.
    pub fn vrcxd_refresh(&self) -> Option<Vec<Row>> {
        let now = self.osc.now().saturating_duration_since(self.started);
        let now = u64::try_from(now.as_millis()).unwrap_or(u64::MAX);
        if !self.look(|s| s.catalog.begin(s.vrcxd_allowed(), now)) {
            return None;
        }
        let reply = self.world.vrcxd(&|| self.lock().vrcxd_allowed());
        self.act(|s| {
            let allowed = s.vrcxd_allowed();
            if !s.catalog.finish(allowed, reply) {
                return None;
            }
            s.set_avatars(s.avatars.to_vec());
            Some(s.library())
        })
    }

    /// Asks for the Python app's settings, which then wait for `import_python`.
    pub fn choose_python(&self) -> Result<Option<PythonSettings>> {
        let Some(_asking) = self.ask() else {
            return Ok(None);
        };
        let Some(value) = self.world.choose_python()? else {
            return Ok(None);
        };
        let profile = profile::read(value).ok_or("Invalid import")?;
        let found = PythonSettings {
            setups: profile.setups.len(),
            imported_from: profile.imported_from.clone().unwrap_or_default(),
        };
        self.act(|s| s.python = Some(profile));
        Ok(Some(found))
    }
    /// Starts again with what `choose_python` found, after a copy of the profile.
    pub fn import_python(&self) -> Result<()> {
        let python = self.look(|s| s.python.clone());
        let mut python = python.ok_or("Choose the Python folder first.")?;
        profile::begin(&mut python, &self.providers);
        // Saved as paused, so that the next start doesn't open the microphone either.
        python.settings.listening = false;
        // What you change while it is saved isn't in the new profile, but it is in the copy.
        let copy = Some("before-import-");
        let started_over = |s: &mut State| {
            s.pause();
            s.python = None;
            s.setup_file = None;
            s.wearing = None;
            s.normal = None;
            s.announcement = None;
            s.history.clear();
            s.restores.clear();
            s.log.clear();
            s.heard.clear();
            s.notice.clear();
            s.rival.clear();
            s.message = greeting(&self.providers);
        };
        self.replace(copy, |_| Ok(Some(python.clone())), started_over)?;
        self.scan();
        self.database();
        Ok(())
    }

    /// Everything, or only what one avatar uses. "" when the dialog was cancelled.
    pub fn export_setup(&self, id: &str) -> Result<String> {
        let (db, avatars) = self.look(|s| (s.db.clone(), s.avatars.clone()));
        let avatar = avatars.iter().find(|a| a.id == id);
        if avatar.is_none() && !id.is_empty() {
            return Err("That avatar's file can't be read. Switch to it in VRChat first.".into());
        }
        let (file, left) = share::export_setup(&db, avatar);
        let text = serde_json::to_string_pretty(&file).map_err(|e| e.to_string())?;
        let Some(_asking) = self.ask() else {
            return Ok(String::new());
        };
        Ok(match self.world.export(&text)? {
            None => String::new(),
            Some(path) if left == 0 => format!("Saved {path}"),
            Some(path) => format!("Saved {path}. Left out {left} that can't be shared"),
        })
    }
    /// The profile as it would be with the file. A large file takes a while, so this doesn't hold the
    /// lock.
    fn merge(&self, db: &Profile, file: &SetupFile, mode: Merge) -> (Profile, Summary) {
        let avatars = self.look(|s| s.avatars.clone());
        share::merge_setup(db, file, mode, &avatars, &reserved)
    }
    /// None when the dialog was cancelled. Nothing changes until `apply_setup`.
    pub fn read_setup(&self) -> Result<Option<Summary>> {
        let Some(_asking) = self.ask() else {
            return Ok(None);
        };
        let Some(text) = self.world.import()? else {
            return Ok(None);
        };
        let file = Arc::new(share::read_setup(&text)?);
        let db = self.look(|s| s.db.clone());
        let (_, summary) = self.merge(&db, &file, Merge::Keep);
        self.act(|s| s.setup_file = Some(file));
        Ok(Some(summary))
    }
    pub fn apply_setup(&self, mode: Merge) -> Result<Applied> {
        let file = self.look(|s| s.setup_file.clone());
        let file = file.ok_or("Choose a setup file first.")?;
        let mut found = Summary::default();
        let mut paused = false;
        let with_file = |db: &Profile| {
            let (mut merged, summary) = self.merge(db, &file, mode);
            found = summary;
            paused = found.changed > 0 && db.settings.listening;
            // Saved as paused, so that the next start doesn't open the microphone either.
            merged.settings.listening = false;
            merged.settings.other.remove(profile::RIVAL_PAUSED);
            Ok((found.changed > 0).then_some(merged))
        };
        let backup = self.replace(Some("before-setup-import-"), with_file, State::pause)?;
        Ok(Applied {
            summary: found,
            backup: backup.flatten(),
            paused,
        })
    }
}
