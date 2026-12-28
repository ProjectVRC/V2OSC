# The V2OSC setup file

**Permissions → Presets and names** exports and imports presets, control names and avatar voice names as one JSON file. People can share it or keep it as a backup, and other programs can read or write it. `crates/core/src/share.rs` is the reference reader and writer.

The file is UTF-8 JSON of at most 32 MiB, by default named `v2osc-setup.json`.

## Example

```json
{
  "format": "v2osc-setup",
  "version": 1,
  "aliases": {
    "avtr_00000000-0000-0000-0000-000000000001": ["fox", "red fox"]
  },
  "menus": { "Clothes": "Outfit" },
  "renames": { "Hat": "Cap" },
  "controls": [
    { "param": "VF12_Tail/Wag", "type": "Bool", "name": "Wag", "aliases": ["wiggle"], "links": [], "menu": "Tail" }
  ],
  "presets": [
    {
      "name": "Winter",
      "aliases": ["snow day"],
      "steps": [{ "param": "VF12_Hat", "type": "Bool", "value": true, "name": "Cap" }]
    }
  ],
  "avatars": {
    "avtr_00000000-0000-0000-0000-000000000001": {
      "controls": [
        {
          "param": "VF12_Hat",
          "type": "Bool",
          "name": "Cap",
          "aliases": ["beanie"],
          "links": ["VF12_Scarf"],
          "menu": "Clothes",
          "autoName": false,
          "inverted": false
        }
      ],
      "presets": [
        { "name": "Dim", "aliases": [], "steps": [{ "param": "Glow", "type": "Float", "value": 0.25 }] }
      ],
      "order": ["VF12_Hat", "Glow"],
      "slots": ["shared", "own"]
    }
  }
}
```

## Top level

Only `format` and `version` are required. A missing section is empty.

| Field | Meaning |
| --- | --- |
| `format` | Always `v2osc-setup`. |
| `version` | The major version, a whole number. This page describes version 1. |
| `aliases` | Avatar ID to the names that wear it by voice. A name has no comma. |
| `menus` | Original menu name to the name shown instead, on every avatar. The menu `Other` cannot be renamed. |
| `renames` | Parameter name without its VRCFury tag to the name used for that control on every avatar where it has no name of its own. |
| `controls` | Controls set for all avatars. |
| `presets` | Presets for all avatars. |
| `avatars` | Avatar ID to that avatar's setup. |

An avatar ID is `avtr_` and then 1 to 64 hexadecimal digits or dashes.

## Control

| Field | Meaning |
| --- | --- |
| `param` | Required. The OSC parameter as VRChat's avatar file names it. |
| `name` | Required, may be empty. The name to say. |
| `type` | `Bool`, `Int` or `Float`. |
| `aliases` | Other words for it. |
| `links` | Other parameters of the same type that take the same value. |
| `menu` | The original menu name, before `menus` is applied. |
| `autoName` | `true` when V2OSC made the name and may make a new one. When missing, the reader decides by comparing the name with its own. |
| `inverted` | `true` when “on” sends off, as for a control called “Hat Disabled”. When missing, the reader decides. |
| `voice` | `false` when voice commands may not use it. Missing means `true`. |
| `removed` | `true` when it is hidden. Missing means `false`. |
| `custom` | `true` when the user added it by hand. Missing means `false`. |

## Preset

`name` is required and not blank. `aliases` holds other phrases. `steps` has at least one step:

| Field | Meaning |
| --- | --- |
| `param` | Required. The parameter to set. |
| `type` | Required. `Bool`, `Int` or `Float`. |
| `value` | Required. `true` or `false`, a whole number from 0 to 255, or a number from 0 to 1. For an inverted control this is what the user sees, not what is sent. |
| `name` | The control's name when the preset was saved. A preset for all avatars falls back to a control with this name where the parameter is missing. |

## Avatar setup

`controls` and `presets` belong to this avatar only. `order` lists parameters in the order shown. `slots` mixes both kinds of presets into one list: `own` takes the next of the avatar's presets, `shared` the next of the top level `presets`. Whatever `order` or `slots` does not mention comes last, and both are empty until the user moves something. When a list has two controls with the same `param`, only the first counts.

## VRCFury tags

VRCFury puts tags such as `VF12_` or `VF_a1b2c3d4_` in front of parameter names and may change them with each upload. Look for the exact name first. Otherwise compare names with all leading tags removed (`^(?:VF\d+_|VF_[a-z0-9]{8}_)+`, ignoring case), but only when a single parameter of the avatar matches that way. Spare copies wrap the original's name, as `VF34_VF12_Hat` does with `VF12_Hat`: when all matches end with the shortest one, that is the one. `VF_Hat` has no tag, since neither a number nor a code follows.

When two entries of one list fit the same parameter only without their tags, V2OSC uses neither in an avatar's own `controls`, as it can't tell which was meant. Of the entries for all avatars it takes the first by `param`. An entry for all avatars whose parameter is missing then falls back to the only control with the same name and type, but never from a left one to a right one.

## Rules for readers

- Refuse a file with another `format` or a higher `version`.
- Ignore fields you do not know. New optional fields do not raise the version.
- Check everything before using anything. One bad value refuses the whole file.
- Treat all text as untrusted. Never insert it as HTML or use it as a path, an address or a command. Refuse `__proto__`, `constructor` and `prototype` as map keys.
- Send a parameter only when the avatar being worn has it, with that type.
- Never run a preset because it was imported.

Limits: names and phrases 200 characters, parameters and menus 500. Lists and maps: 5000 avatars, 20000 `menus` or `renames`, 10000 controls or `order` entries, 2000 presets, 4000 `slots`, 10000 steps in a preset, 1000 `links`, and 200 `aliases`.

## Never in the file

Settings, devices, the wake word, tokens, server addresses, file paths, chat messages, announcements, Automatic rules and height. The writer copies only the fields above. Names people typed themselves are included as they are.

## How V2OSC imports

Importing merges. V2OSC shows what is new and what differs, then asks. It keeps what the user has where the two differ, unless they choose “Replace matching”. Importing the same file twice changes nothing the second time.

| Part | It conflicts when |
| --- | --- |
| `aliases` | another avatar already answers to the name. Replacing moves the name. A further name for the same avatar is simply added. |
| `menus`, `renames` | the same key already has another name. |
| `controls` for all avatars | the same parameter is already set for all avatars, was changed on one of them, or has another name in the user's `renames`. |
| An avatar's `controls` | the same parameter was changed on this avatar, or has another name in the user's `renames`. Controls that were saved but never changed are filled in as new. |
| `presets` | a preset of that kind has the same name after V2OSC normalizes it (case, punctuation, number words). An avatar's own preset also conflicts with a preset for all avatars whose name or phrase it has as its name, because it would hide it. |
| `order` and `slots` | the avatar already has another layout. |

### Phrases

An import does not change what the user can already say. V2OSC compares what each phrase does on each avatar before and after, and leaves parts of the file out, in both modes:

- A phrase that is one of V2OSC's own commands, whether or not its group is switched on: the camera, size, mute, safe mode and movement commands, `undo`, `switch back`, `stop listening`, `stay awake`, `stay awake off`, `clear chatbox` and everything that starts with `say`. For a control this covers all it answers to, so a slider cannot be called “zoom”, but a toggle can.
- A phrase that another preset, control or avatar voice name of the user already answers to. “Replace matching” replaces an item only with the item it matches. The one exception is an avatar voice name, which moves to the avatar in the file.

When it is one of several phrases, only that phrase is left out. When it is the name of the item, the whole item is. Menu names and `renames` are left out in the same way. The user sees how many were left out.

When keeping their own, everything else the user made stays as it was too: a control they changed keeps all its phrases, and a control their presets use is not removed, inverted or linked by the file. A control the user never changed takes its settings from the file, so its automatic name may stop working. Phrases that two items of the same file share are left as they are.

### Automatic rules and layout

A preset whose name an Automatic rule already uses is always left out unless it is identical to the one there, because the rule would then run it. Controls set for all avatars still win over an avatar's own, as everywhere in V2OSC.

The old profile is first copied to `%LOCALAPPDATA%\V2OSC-Rust\before-setup-import-*.json`.
