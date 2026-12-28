//! Reading the saved profile, and the rules every start begins with.

use super::{Providers, World, saver::Saver};
use serde_json::Value;
use v2osc_core::model::Profile;

/// One odd entry costs only that entry, see `v2osc_core::model`. None when it isn't a profile at all.
pub fn read(value: Value) -> Option<Profile> {
    value
        .is_object()
        .then(|| serde_json::from_value(value).ok())?
}
/// Marks a pause that another program caused and you didn't ask for.
pub const RIVAL_PAUSED: &str = "rivalPaused";

/// Listening is as you left it, and what was allowed counts only for the server it was allowed for.
pub fn begin(profile: &mut Profile, providers: &Providers) {
    let s = &mut profile.settings;
    if s.other.remove(RIVAL_PAUSED) == Some(Value::Bool(true)) {
        s.listening = true;
    }
    // Early versions saved what the browser called a device, which the lists don't show any more.
    for name in [&mut s.mic, &mut s.speaker] {
        *name = crate::audio::device_name(name).to_owned();
    }
    if s.stt_origin.as_ref() != Some(&providers.stt) {
        s.remote = false;
        s.retry_remote = false;
    }
    if s.tts_origin.as_ref() != Some(&providers.tts) {
        s.feedback = false;
    }
    s.stt_origin = Some(providers.stt.clone());
    s.tts_origin = Some(providers.tts.clone());
    s.use_vrcxd &= s.vrcxd_origin == providers.vrcxd.origin;
    s.vrcxd_origin.clone_from(&providers.vrcxd.origin);
}
/// The profile to start with, and what to say about it.
pub fn first(world: &dyn World, saver: &Saver, providers: &Providers) -> (Profile, String) {
    // The next save replaces the file, so there has to be a copy of it first.
    let what = "Your settings couldn't be read, so V2OSC started without them.";
    let keep = || match world.keep_unreadable() {
        Ok(name) => format!("{what} The file as it was is kept as {name}."),
        Err(e) => {
            let why =
                format!("Nothing is saved, because profile.json can't be read or copied: {e}");
            saver.block(why.clone());
            format!("{what} {why}")
        }
    };
    let import = || {
        let Some((value, damaged)) = world.find_python()? else {
            return Ok(None);
        };
        let mut profile = read(value).ok_or("Invalid import")?;
        // You get to look it over before the microphone opens.
        profile.settings.listening = false;
        let bytes = serde_json::to_vec(&profile).map_err(|e| e.to_string())?;
        world.save(&bytes)?;
        let mut notice =
            "Imported Python settings. Review permissions and audio before resuming.".to_owned();
        if !damaged.is_empty() {
            notice += " Left out, because it is damaged: ";
            notice += &damaged.join(", ");
        }
        Ok::<_, String>(Some((profile, notice)))
    };
    let loaded = world.load().map(|found| found.map(read));
    let (mut profile, notice) = match loaded {
        Ok(Some(Some(profile))) => (profile, String::new()),
        Ok(None) => match import() {
            Ok(Some(imported)) => imported,
            Ok(None) => (Profile::default(), String::new()),
            Err(e) => (Profile::default(), format!("Python import failed. {e}")),
        },
        Ok(Some(None)) | Err(_) => (Profile::default(), keep()),
    };
    begin(&mut profile, providers);
    (profile, notice)
}

#[cfg(test)]
mod device_names {
    use super::*;
    #[test]
    fn a_name_from_the_browser_becomes_the_one_in_the_list() {
        let mut profile = Profile::default();
        profile.settings.mic = "Microphone (Fox) (046d:0a8f)".into();
        profile.settings.speaker = "Speakers (Fox)".into();
        begin(&mut profile, &Providers::default());
        assert_eq!(profile.settings.mic, "Microphone (Fox)");
        assert_eq!(profile.settings.speaker, "Speakers (Fox)");
    }
}
