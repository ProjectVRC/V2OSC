"""Checks that don't touch VRChat or the microphone.

Run:  .venv\\Scripts\\python -m unittest discover tests -v
"""
import io
import json
import os
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest import mock
import wave

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

import actions  # noqa: E402
import app  # noqa: E402
import commands  # noqa: E402
import core as core_module  # noqa: E402
import discover  # noqa: E402
import names  # noqa: E402
import secondtry  # noqa: E402
import sounds  # noqa: E402
import voice  # noqa: E402
import vrchat  # noqa: E402

AVATAR = "avtr_00000000-0000-0000-0000-000000000001"

# Never the real VRChat or VRCX folders: some of these tests change files.
NOWHERE = os.path.join(tempfile.gettempdir(), "v2osc-tests-no-such-folder")
vrchat.OSC_DIR = vrchat.VRCX_FOLDER = NOWHERE


class FakeSender:
    def __init__(self):
        self.sent = []

    def send(self, address, value, kind):
        self.sent.append((address, value, kind))


def fake_core(folder):
    def param(name, kind):
        address = "/avatar/parameters/" + name.replace(" ", "_")
        return {"name": name, "input": {"address": address, "type": kind}}

    path = os.path.join(folder, AVATAR + ".json")
    with open(path, "w") as handle:
        json.dump({"id": AVATAR, "name": "Test", "parameters": [
            param("Toggle/ACCESSORIES Menu/Glasses", "Bool"),
            param("Toggle/BOTTOM Menu/Heels", "Bool"),
            param("Toggle/TOP Menu/Mini Dress", "Bool"),
            param("Toggle/TOP Menu/Dress", "Bool"),
            param("Radial/MATS Menu/Muscle Tone", "Float"),
            param("VF_x_Toggle/TOP Menu/Dress/Latched", "Bool"),
        ]}, handle)
    core = core_module.Core(os.path.join(folder, "data"), FakeSender())
    core.settings.update(wake="computer", mode="each", listening=True)
    core.files = {AVATAR: path}
    core.switch(AVATAR)
    return core


class Basics(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.folder)
        self.core = fake_core(self.folder)

    def test_names(self):
        for raw, wanted in [("Toggle/TOP Menu/Mini Dress", "Mini Dress"),
                            ("(s-b)FaceMask", "Face Mask"), ("(s-b)ShoulderPadL", "Shoulder Pad Left"),
                            ("FURCOAT", "Fur Coat"), ("C.Eyes", "Eye Color"), ("Top2", "Top 2")]:
            self.assertEqual(names.clean(raw), wanted)
        self.assertEqual(names.spoken("Top 2"), "top two")
        self.assertEqual(names.menu_of("Toggle/V7_MainMenu/LongHair"), "Main")

    def test_osc_round_trip(self):
        for value, kind in [(True, "Bool"), (False, "Bool"), (3, "Int"), (0.5, "Float"), ("avtr_1", "String")]:
            self.assertEqual(vrchat.decode(vrchat.encode("/a/b c", value, kind)), ("/a/b c", value))
        self.assertIsNone(vrchat.decode(b"junk"))

    def test_controls_skip_internal_copies(self):
        self.assertEqual([c["name"] for c in self.core.controls],
                         ["Glasses", "Heels", "Mini Dress", "Dress", "Muscle Tone"])

    def test_commands(self):
        sent = self.core.sender.sent
        self.assertFalse(self.core.hear("glasses on"))             # no wake word
        self.assertTrue(self.core.hear("computer glasses on"))
        self.assertTrue(self.core.hear("computer glasses"))        # flips
        self.assertTrue(self.core.hear("computer muscle tone fifty"))
        self.assertEqual([s[1] for s in sent], [True, False, 0.5])
        self.assertEqual(sent[0][0], "/avatar/parameters/Toggle/ACCESSORIES_Menu/Glasses")

    def test_flip_needs_a_known_state(self):
        self.assertFalse(self.core.hear("computer heels"))  # so no success sound
        self.assertEqual(self.core.sender.sent, [])

    def test_paused_and_stay_awake(self):
        self.core.settings["listening"] = False
        self.assertFalse(self.core.hear("computer glasses on"))
        self.core.settings.update(listening=True, mode="stay")
        self.core.hear("computer")
        self.assertTrue(self.core.hear("heels on"))

    def test_shared_names_are_skipped(self):
        for control in self.core.controls:
            control["name"] = "Thing"
        found, clashes = commands.table(self.core.controls)
        self.assertNotIn("thing on", found)
        self.assertIn("thing on", clashes)

    def test_old_speech_is_dropped_after_a_change(self):
        heard_for = self.core.version
        self.core.switch(AVATAR, fresh=True)
        self.assertFalse(self.core.hear("computer glasses on", heard_for))
        self.assertTrue(self.core.hear("computer glasses on", self.core.version))

    def test_clicks_and_polls_for_another_avatar_are_ignored(self):
        other = "avtr_00000000-0000-0000-0000-000000000002"
        glasses = self.core.controls[0]
        self.assertIsNone(self.core.press(other, glasses["param"], True))
        stale = (self.core.generation, time.monotonic())
        self.core.switch(AVATAR, fresh=True)
        self.core.apply_poll((AVATAR, {glasses["address"]: True}), stale[1], stale[0])
        self.assertEqual(self.core.values, {})
        self.assertEqual(self.core.sender.sent, [])

    def test_poll_does_not_undo_a_newer_command(self):
        address = self.core.controls[0]["address"]
        generation, started = self.core.generation, time.monotonic()
        time.sleep(0.05)
        self.core.hear("computer glasses on")
        self.core.apply_poll((AVATAR, {address: False}), started, generation)
        self.assertTrue(self.core.values[address])

    def test_broken_file_leaves_no_old_controls(self):
        other = "avtr_00000000-0000-0000-0000-000000000002"
        path = os.path.join(self.folder, "bad.json")
        for text in ["[]", '{"parameters": null}', "not json"]:
            with open(path, "w") as handle:
                handle.write(text)
            self.core.files[other] = path
            self.core.switch(other, fresh=True)
            self.assertEqual(self.core.controls, [])
            self.assertFalse(self.core.avatar["loaded"])
        with open(path, "w") as handle:  # the file arrives late
            json.dump({"id": "../../x", "name": "Late", "parameters": []}, handle)
        self.core.switch(other)
        self.assertEqual((self.core.avatar["id"], self.core.avatar["name"]), (other, "Late"))

    def editor_rows(self):
        return self.core.build_controls(self.core.load_avatar(AVATAR))

    def test_removed_menu_control_stays_removed_until_restored(self):
        rows = self.editor_rows()
        rows[0]["removed"] = True
        self.assertTrue(self.core.save_setup(AVATAR, rows))
        self.core.switch(AVATAR)
        self.assertNotIn("Glasses", [c["name"] for c in self.core.controls])
        self.assertFalse(self.core.hear("computer glasses on"))
        rows = self.editor_rows()
        next(c for c in rows if c["name"] == "Glasses")["removed"] = False
        self.core.save_setup(AVATAR, rows)
        self.assertTrue(self.core.hear("computer glasses on"))

    def test_removed_custom_control_is_deleted(self):
        param = "VF_x_Toggle/TOP Menu/Dress/Latched"
        rows = self.editor_rows()
        rows.append({"param": param, "name": "Secret", "also": [], "custom": True})
        self.core.save_setup(AVATAR, rows)
        self.assertTrue(self.core.hear("computer secret on"))
        self.core.save_setup(AVATAR, [c for c in self.editor_rows() if c["name"] != "Secret"])
        self.assertNotIn("Secret", [c["name"] for c in self.editor_rows()])

    def preset(self, name, **states):
        params = {c["name"].lower().replace(" ", "_"): c["param"] for c in self.core.controls}
        return {"name": name, "also": [],
                "steps": [{"param": params[k], "value": v} for k, v in states.items()]}

    def test_preset_sets_everything_it_lists_off_first(self):
        preset = self.preset("beach day", glasses=True, dress=False, muscle_tone=0.8)
        self.assertTrue(self.core.save_setup(AVATAR, self.editor_rows(), [preset]))
        self.assertIn("computer beach day", self.core.vocabulary())
        self.assertTrue(self.core.hear("computer beach day"))
        sent = [(s[0].rsplit("/", 1)[1], s[1]) for s in self.core.sender.sent]
        self.assertEqual(sent, [("Dress", False), ("Glasses", True), ("Muscle_Tone", 0.8)])
        self.core.save_setup(AVATAR, self.editor_rows())  # saving controls keeps presets
        self.assertEqual([p["name"] for p in self.core.presets], ["beach day"])

    def test_preset_named_like_a_toggle_is_reported_not_guessed(self):
        self.core.save_setup(AVATAR, self.editor_rows(), [self.preset("glasses", heels=True)])
        self.assertIn("voice skips it", self.core.preset_problems(AVATAR))
        self.assertFalse(self.core.hear("computer glasses"))
        self.assertEqual(self.core.sender.sent, [])

    def test_test_button_switches_back(self):
        tone = self.core.controls[-1]
        self.core.values[tone["address"]] = 0.3
        self.core.test_param(AVATAR, tone["param"])
        self.core.test_param(AVATAR, tone["param"])
        self.assertEqual([s[1] for s in self.core.sender.sent], [1.0, 0.3])

    def test_undo_steps_back_one_command_at_a_time(self):
        glasses, heels, mini, dress, tone = self.core.controls
        self.core.values.update({c["address"]: False for c in (glasses, heels, mini)})
        self.core.values.update({dress["address"]: True, tone["address"]: 0.2})
        self.core.hear("computer glasses on")
        self.core.hear("computer muscle tone fifty")
        self.core.hear("computer glasses on")  # changes nothing, so isn't counted
        self.core.sender.sent.clear()
        self.assertIn("computer undo", self.core.vocabulary())
        self.assertTrue(self.core.hear("computer undo"))
        self.assertTrue(self.core.hear("computer undo"))
        self.assertFalse(self.core.hear("computer undo"))
        self.assertEqual([s[1] for s in self.core.sender.sent], [0.2, False])

    def test_undo_restores_what_the_avatar_switched_off_by_itself(self):
        mini, dress = self.core.controls[2:4]
        self.core.values.update({mini["address"]: False, dress["address"]: True})
        self.core.hear("computer mini dress on")
        self.core.on_message(dress["address"], False)  # the avatar's own doing
        self.core.sender.sent.clear()
        self.core.hear("computer undo")
        self.assertEqual([(s[0], s[1]) for s in self.core.sender.sent],
                         [(mini["address"], False), (dress["address"], True)])

    def test_undo_takes_back_an_avatar_switch(self):
        other = "avtr_00000000-0000-0000-0000-000000000002"
        self.core.wear(other)
        self.core.switch(other, fresh=True)
        self.core.hear("computer undo")
        self.assertEqual(self.core.sender.sent[-1], ("/avatar/change", AVATAR, "String"))
        self.core.switch(AVATAR, fresh=True)
        self.assertFalse(self.core.hear("computer undo"))  # no flip-flopping

    def test_numbers_can_be_said_naturally(self):
        for said in ["muscle tone fifty percent", "muscle tone to seventy",
                     "set muscle tone to a hundred percent", "muscle tone two"]:
            self.assertTrue(self.core.hear("computer " + said), said)
        self.assertEqual([s[1] for s in self.core.sender.sent], [0.5, 0.7, 1.0, 0.02])

    def test_whole_number_settings_take_a_number(self):
        outfit = {"param": "Outfit", "name": "Outfit", "type": "Int", "address": "/avatar/parameters/Outfit"}
        self.core.controls.append(outfit)
        self.assertTrue(self.core.hear("computer outfit three"))
        self.assertIn("Outfit \u2192 3", self.core.log[0]["result"])
        self.assertTrue(self.core.hear("computer set outfit to one"))
        self.assertTrue(self.core.hear("computer outfit off"))
        self.assertEqual([(s[1], s[2]) for s in self.core.sender.sent], [(3, "Int"), (1, "Int"), (0, "Int")])

    def test_clashing_number_phrases_are_reported_by_name(self):
        clashes = {"set tone to fifty percent", "tone to two", "tone fifty", "set list on"}
        self.assertEqual(commands.clashing_names(clashes), ["set list", "tone"])

    def test_status_words_are_dropped_and_disabled_works_backwards(self):
        found = {c["name"]: c for c in discover.toggles([
            {"param": p, "type": "Bool", "address": "/avatar/parameters/" + p}
            for p in ["LipTrackingActive", "FacialExpressionsDisabled", "Visemes Enable",
                      "mpb/isEnable", "Sword", "SwordEnabled"]])}
        self.assertEqual(sorted(found), ["Facial Expressions", "Is Enable", "Lip Tracking",
                                         "Sword", "Sword Enabled", "Visemes"])
        faces = found["Facial Expressions"]
        self.core.controls.append(faces)
        self.core.hear("computer facial expressions on")    # on means "not disabled"
        self.assertEqual(self.core.sender.sent[-1][1], False)
        self.assertTrue(self.core.shown(faces))
        self.core.hear("computer facial expressions")       # flips
        self.assertEqual(self.core.sender.sent[-1][1], True)
        self.core.apply_steps("x", [{"param": faces["param"], "value": True}])
        self.assertEqual(self.core.sender.sent[-1][1], False)
        self.core.hear("computer undo")
        self.assertEqual(self.core.sender.sent[-1][1], True)

    def test_reset_brings_back_the_automatic_names(self):
        rows = self.editor_rows()
        rows[0].update(name="Specs", also=["goggles"])
        rows[1]["removed"] = True
        rows.append({"param": "VF_x_Toggle/TOP Menu/Dress/Latched", "name": "Secret",
                     "also": [], "custom": True})
        preset = self.preset("beach day", dress=False)
        self.core.save_setup(AVATAR, rows, [preset])
        mine = [c for c in self.editor_rows() if c["custom"]]
        self.core.save_setup(AVATAR, self.core.default_controls(AVATAR) + mine)
        self.assertEqual([c["name"] for c in self.core.controls],
                         ["Glasses", "Heels", "Mini Dress", "Dress", "Muscle Tone", "Secret"])
        self.assertEqual(self.core.controls[0]["also"], [])
        self.assertEqual(self.core.labels, {})  # or the rename would come straight back
        self.assertEqual([p["name"] for p in self.core.presets], ["beach day"])

    def wear_second_avatar(self):
        """Different folders and no muscle tone, plus something new."""
        other = "avtr_00000000-0000-0000-0000-000000000009"
        path = os.path.join(self.folder, other + ".json")
        params = [("Toggle/Extra Menu/Glasses", "Bool"), ("Toggle/TOP Menu/Dress", "Bool"),
                  ("Toggle/TOP Menu/Cape", "Bool"), ("VF_x_Toggle/TOP Menu/Dress/Latched", "Bool")]
        with open(path, "w") as handle:
            json.dump({"id": other, "name": "Second", "parameters": [
                {"name": n, "input": {"address": "/avatar/parameters/" + n.replace(" ", "_"), "type": t}}
                for n, t in params]}, handle)
        self.core.files[other] = path
        self.core.switch(other, fresh=True)
        self.core.sender.sent.clear()
        return other

    def sent_names(self):
        return sorted((s[0].rsplit("/", 1)[1], s[1]) for s in self.core.sender.sent)

    def test_global_preset_works_on_other_avatars(self):
        preset = {**self.preset("cozy", glasses=True, dress=False, muscle_tone=0.8), "global": True}
        self.core.save_setup(AVATAR, self.editor_rows(), [preset])
        self.assertEqual(self.core.own_presets(AVATAR), [])
        self.wear_second_avatar()
        self.assertIn("computer cozy", self.core.vocabulary())
        self.assertTrue(self.core.hear("computer cozy"))
        self.assertEqual(self.sent_names(), [("Dress", False), ("Glasses", True)])

    def test_editing_a_global_preset_elsewhere_keeps_the_rest(self):
        preset = {**self.preset("cozy", glasses=True, muscle_tone=0.8), "global": True}
        self.core.save_setup(AVATAR, self.editor_rows(), [preset])
        other = self.wear_second_avatar()
        rows = self.core.build_controls(self.core.load_avatar(other))
        shown = self.core.editor_presets(other, rows)[0]
        self.assertEqual([s["param"] for s in shown["steps"]], ["Toggle/Extra Menu/Glasses"])
        self.assertEqual([s["name"] for s in shown["elsewhere"]], ["Muscle Tone"])
        shown["steps"][0]["value"] = False
        shown["steps"].append({"param": "Toggle/TOP Menu/Cape", "value": True})
        self.core.save_setup(other, rows, [shown])
        self.core.hear("computer cozy")
        self.assertEqual(self.sent_names(), [("Cape", True), ("Glasses", False)])
        self.core.switch(AVATAR, fresh=True)
        self.core.sender.sent.clear()
        self.core.hear("computer cozy")
        self.assertEqual(self.sent_names(), [("Glasses", False), ("Muscle_Tone", 0.8)])

    def test_an_avatars_own_preset_beats_a_global_one(self):
        mine = self.preset("cozy", heels=True)
        shared = {**self.preset("cozy", glasses=True), "global": True}
        self.core.save_setup(AVATAR, self.editor_rows(), [mine, shared])
        self.core.hear("computer cozy")
        self.assertEqual(self.sent_names(), [("Heels", True)])
        self.core.save_setup(AVATAR, self.editor_rows())  # saving toggles keeps both
        self.assertEqual(len(self.core.global_presets()), 1)

    def rows_of(self, avatar_id):
        return self.core.build_controls(self.core.load_avatar(avatar_id))

    def test_toggle_set_for_all_avatars(self):
        rows = self.editor_rows()
        rows[0].update(name="Specs", also=["goggles"], shared=True)   # Glasses
        rows[3].update(removed=True, shared=True)                     # Dress
        self.core.save_setup(AVATAR, rows)
        other = self.wear_second_avatar()  # Glasses sits in a different folder here
        self.assertEqual(sorted(c["name"] for c in self.core.controls), ["Cape", "Specs"])
        self.assertTrue(self.core.hear("computer goggles on"))
        rows = self.rows_of(other)  # edit it from the second avatar
        next(c for c in rows if c["name"] == "Specs")["name"] = "Shades"
        self.core.save_setup(other, rows)
        self.core.switch(AVATAR, fresh=True)
        self.assertIn("Shades", [c["name"] for c in self.core.controls])
        self.assertNotIn("Dress", [c["name"] for c in self.core.controls])
        self.assertEqual(len(self.core.global_controls()), 2)

    def test_unticking_all_avatars_stops_sharing(self):
        rows = self.editor_rows()
        rows[0].update(name="Specs", shared=True)
        self.core.save_setup(AVATAR, rows)
        rows = self.editor_rows()
        next(c for c in rows if c["name"] == "Specs")["shared"] = False
        self.core.save_setup(AVATAR, rows)
        self.assertEqual(self.core.global_controls(), [])
        self.assertIn("Specs", [c["name"] for c in self.core.controls])  # still named here
        self.wear_second_avatar()
        self.assertIn("Glasses", [c["name"] for c in self.core.controls])

    def test_added_control_for_all_avatars(self):
        param = "VF_x_Toggle/TOP Menu/Dress/Latched"  # never listed by itself
        rows = self.editor_rows()
        rows.append({"param": param, "name": "Gown", "also": [], "custom": True, "shared": True})
        self.core.save_setup(AVATAR, rows)
        other = self.wear_second_avatar()
        self.assertTrue(self.core.hear("computer gown on"))
        self.core.save_setup(other, [c for c in self.rows_of(other) if c["name"] != "Gown"])
        self.assertEqual(self.core.global_controls(), [])  # deleted everywhere

    def test_added_control_stays_added_when_edited_where_it_is_listed(self):
        param = "Toggle/TOP Menu/Dress"
        rows = [c for c in self.editor_rows() if c["param"] != param]
        rows.append({"param": param, "name": "Gown", "also": [], "custom": True, "shared": True})
        self.core.save_setup(AVATAR, rows)
        other = self.wear_second_avatar()  # lists Dress as an ordinary toggle
        self.core.save_setup(other, self.rows_of(other))
        self.assertTrue(self.core.global_controls()[0]["custom"])

    def test_stopping_sharing_gives_other_avatars_their_own_settings_back(self):
        other = self.wear_second_avatar()
        secret = "VF_x_Toggle/TOP Menu/Dress/Latched"
        rows = self.rows_of(other)
        next(c for c in rows if c["name"] == "Glasses")["also"] = ["specs"]
        next(c for c in rows if c["name"] == "Cape")["removed"] = True
        rows.append({"param": secret, "name": "Mine", "also": [], "custom": True})
        self.core.save_setup(other, rows)
        rows = self.rows_of(AVATAR)
        rows[0].update(name="Shades", shared=True)
        rows.append({"param": secret, "name": "Theirs", "also": [], "custom": True, "shared": True})
        self.core.save_setup(AVATAR, rows)
        self.core.save_setup(other, self.rows_of(other))  # an unrelated save while shared
        rows = self.rows_of(AVATAR)
        for row in rows:
            row["shared"] = False
        self.core.save_setup(AVATAR, rows)
        rows = {c["name"]: c for c in self.rows_of(other)}
        self.assertEqual(rows["Glasses"]["also"], ["specs"])
        self.assertTrue(rows["Cape"]["removed"])
        self.assertIn("Mine", rows)

    def test_global_preset_survives_repeated_saves_around_a_removed_toggle(self):
        preset = {**self.preset("cozy", glasses=True), "global": True}
        self.core.save_setup(AVATAR, self.editor_rows(), [preset])
        rows = self.editor_rows()
        rows[0]["removed"] = True
        self.core.save_setup(AVATAR, rows)
        stale = self.core.editor_presets(AVATAR, core_module.active(self.editor_rows()))
        rows = self.editor_rows()
        rows[0]["removed"] = False
        for _ in range(3):  # the window keeps sending what it first loaded
            self.core.save_setup(AVATAR, rows, stale)
        self.assertEqual([s["param"] for s in self.core.global_presets()[0]["steps"]],
                         ["Toggle/ACCESSORIES Menu/Glasses"])

    def test_new_control_and_global_preset_in_one_save(self):
        secret = "VF_x_Toggle/TOP Menu/Dress/Latched"
        rows = self.editor_rows()
        rows.append({"param": secret, "name": "Gown", "also": [], "custom": True})
        preset = {"name": "ball", "also": [], "global": True,
                  "steps": [{"param": secret, "value": True}]}
        self.core.save_setup(AVATAR, rows, [preset])
        self.assertEqual(self.core.global_presets()[0]["steps"],
                         [{"param": secret, "value": True, "name": "Gown"}])

    def test_the_same_parameter_beats_a_similar_name(self):
        secret = "VF_x_Toggle/TOP Menu/Dress/Latched"
        rows = self.editor_rows()
        rows.append({"param": secret, "name": "Cape", "also": [], "custom": True, "shared": True})
        self.core.save_setup(AVATAR, rows)
        self.wear_second_avatar()  # has its own "Cape", and the parameter too, unlisted
        self.assertIn(secret, [c["param"] for c in self.core.controls if c.get("shared")])

    def test_a_slow_poll_cannot_undo_a_newer_avatar_change(self):
        two, three = self.add_avatar(2, "Two"), self.add_avatar(3, "Three")
        load = self.core.load_avatar

        def slow(avatar_id):
            if avatar_id == two:
                self.core.switch(three, fresh=True)  # announced while we were reading
            return load(avatar_id)
        self.core.load_avatar = slow
        self.core.apply_poll((two, {}), time.monotonic(), self.core.generation)
        self.assertEqual(self.core.avatar["id"], three)

    def test_presets_keep_whole_numbers(self):
        outfit = {"param": "Outfit", "name": "Outfit", "type": "Int", "address": "/avatar/parameters/Outfit"}
        steps = core_module.clean_steps([{"param": "Outfit", "value": 3, "int": True},
                                         {"param": "Tone", "value": 1}])
        self.assertEqual([s["value"] for s in steps], [3, 1.0])
        self.core.controls.append(outfit)
        self.core.apply_steps("x", steps)
        self.assertEqual(self.core.sender.sent, [("/avatar/parameters/Outfit", 3, "Int")])
        self.assertEqual(len(core_module.match_steps(steps[:1], [outfit])[0]), 1)

    def test_undo_says_so_when_the_old_value_was_unknown(self):
        other = "avtr_00000000-0000-0000-0000-000000000002"
        self.core.history = [("wear", other)]
        self.core.hear("computer glasses on")  # nothing known about glasses yet
        self.core.sender.sent.clear()
        self.assertFalse(self.core.hear("computer undo"))
        self.assertIn("Can't undo that", self.core.log[0]["result"])
        self.assertEqual(self.core.sender.sent, [])  # and no surprise avatar switch

    def test_undo_leaves_later_changes_of_yours_alone(self):
        mini, dress = self.core.controls[2:4]
        self.core.values.update({mini["address"]: False, dress["address"]: True})
        self.core.hear("computer mini dress on")
        time.sleep(0.6)
        self.core.on_message(dress["address"], False)  # you, in VRChat's menu
        self.core.sender.sent.clear()
        self.core.hear("computer undo")
        self.assertEqual([s[0] for s in self.core.sender.sent], [mini["address"]])

    def test_a_reloaded_avatar_forgets_toggle_history(self):
        self.core.values[self.core.controls[0]["address"]] = False
        self.core.hear("computer glasses on")
        self.core.switch(AVATAR, fresh=True)
        self.assertFalse(self.core.hear("computer undo"))

    def test_try_says_when_something_was_not_applied(self):
        self.assertFalse(self.core.press_preset(
            "avtr_00000000-0000-0000-0000-000000000002", "x", [])["ok"])
        steps = self.preset("x", glasses=True)["steps"] + [{"param": "Unsaved", "value": True}]
        reply = self.core.press_preset(AVATAR, "x", steps)
        self.assertFalse(reply["ok"])
        self.assertIn("Press Save", reply["message"])

    def test_a_long_name_you_put_back_stays(self):
        path = os.path.join(self.folder, AVATAR + ".json")
        with open(path, "w") as handle:
            json.dump({"id": AVATAR, "name": "Test", "parameters": [
                {"name": "LipActive", "input": {"address": "/avatar/parameters/LipActive",
                                                "type": "Bool"}}]}, handle)
        rows = self.editor_rows()
        self.assertEqual(rows[0]["name"], "Lip")
        rows[0]["name"] = "Lip Active"
        self.core.save_setup(AVATAR, rows)
        self.core.save_setup(AVATAR, self.editor_rows())
        self.assertEqual(self.editor_rows()[0]["name"], "Lip Active")

    def test_preset_named_like_a_toggle_command_is_reported(self):
        self.core.save_setup(AVATAR, self.editor_rows(), [self.preset("glasses off", heels=True)])
        self.assertIn("glasses off", self.core.preset_problems(AVATAR))

    SECRET = "VF_x_Toggle/TOP Menu/Dress/Latched"

    def test_an_inherited_removal_does_not_delete_your_own_control(self):
        other = self.wear_second_avatar()
        rows = self.rows_of(other)
        rows.append({"param": self.SECRET, "name": "Heels", "also": ["cap"], "custom": True})
        self.core.save_setup(other, rows)
        rows = self.editor_rows()
        rows[1].update(removed=True, shared=True)  # Heels
        self.core.save_setup(AVATAR, rows)
        self.core.save_setup(other, self.rows_of(other))  # no changes
        self.assertEqual(len(self.core.global_controls()), 1)
        self.assertFalse(self.core.global_controls()[0]["custom"])
        self.assertIn(self.SECRET, [c["param"] for c in self.core.saved_controls(other)])

    def share_a_control_of_mine(self):
        rows = self.editor_rows()
        rows.append({"param": self.SECRET, "name": "Gown", "also": [], "custom": True})
        self.core.save_setup(AVATAR, rows)
        rows = self.editor_rows()
        next(c for c in rows if c["name"] == "Gown")["shared"] = True
        self.core.save_setup(AVATAR, rows)
        return self.wear_second_avatar()

    def test_unsharing_elsewhere_leaves_the_control_where_you_made_it(self):
        other = self.share_a_control_of_mine()
        rows = self.rows_of(other)
        next(c for c in rows if c["name"] == "Gown")["shared"] = False
        self.core.save_setup(other, rows)
        self.assertEqual(self.core.global_controls(), [])
        self.assertIn("Gown", [c["name"] for c in self.editor_rows()])

    def test_deleting_elsewhere_also_removes_it_where_you_made_it(self):
        other = self.share_a_control_of_mine()
        self.core.save_setup(other, [c for c in self.rows_of(other) if c["name"] != "Gown"])
        self.assertEqual(self.core.global_controls(), [])
        self.assertNotIn("Gown", [c["name"] for c in self.editor_rows()])

    def test_an_out_of_date_window_cannot_unshare(self):
        rows = self.editor_rows()
        stale = [dict(c) for c in rows]  # loaded before anything was shared
        rows[0].update(shared=True)
        self.core.save_setup(AVATAR, rows)
        self.core.save_setup(AVATAR, stale)
        self.assertEqual(len(self.core.global_controls()), 1)

    def test_saving_again_does_not_reorder_shared_settings(self):
        rows = self.editor_rows()
        rows[0].update(name="Blue", shared=True)
        self.core.save_setup(AVATAR, rows)
        entries = self.core.global_controls()
        entries.append({**entries[0], "param": "Toggle/Head/Glasses", "name": "Red"})
        with open(self.core.global_controls_path(), "w") as handle:
            json.dump(entries, handle)
        other = self.wear_second_avatar()  # both entries can only match by name
        names_seen = []
        for _ in range(4):
            self.core.save_setup(other, self.rows_of(other))
            names_seen.append(next(c["name"] for c in self.rows_of(other)
                                   if c["param"] == "Toggle/Extra Menu/Glasses"))
        self.assertEqual(len(set(names_seen)), 1, names_seen)

    def test_a_toggle_and_a_slider_can_share_a_preset_parameter(self):
        preset = {"name": "cozy", "also": [], "global": True, "shown": {},
                  "steps": [{"param": "Toggle/Hat", "value": 0.5}],
                  "elsewhere": [{"param": "Toggle/Hat", "value": True, "name": "Hat"}]}
        merged = self.core.merge_global(preset, [])
        self.assertEqual([s["value"] for s in merged["steps"]], [0.5, True])

    def test_setting_the_original_parameter_keeps_both_choices(self):
        step = {"param": "A/Hat", "value": True, "name": "Hat"}
        preset = {"name": "x", "also": [], "shown": {"B/Hat": step}, "elsewhere": [],
                  "steps": [{"param": "B/Hat", "value": True}, {"param": "A/Hat", "value": False}]}
        merged = self.core.merge_global(preset, [])
        self.assertEqual({s["param"]: s["value"] for s in merged["steps"]},
                         {"A/Hat": False, "B/Hat": True})

    def test_a_stale_poll_cannot_fill_in_a_reloaded_avatar(self):
        two = self.add_avatar(2, "Two")
        load = self.core.load_avatar
        announced = []

        def slow(avatar_id):
            if avatar_id == two and not announced:
                announced.append(True)
                self.core.switch(two, fresh=True)
            return load(avatar_id)
        self.core.load_avatar = slow
        self.core.apply_poll((two, {"/a/hat": True}), time.monotonic(), self.core.generation)
        self.assertEqual(self.core.values, {})

    def test_the_order_of_saved_steps_does_not_change_the_match(self):
        controls = [{"param": "A/Hat", "name": "Gown", "type": "Bool"},
                    {"param": "A/Shoes", "name": "Shoes", "type": "Bool"}]
        steps = [{"param": "B/Shoes", "value": True, "name": "Gown"},
                 {"param": "B/Hat", "value": False, "name": "Hat"}]
        matched = [sorted((c["param"], e["param"]) for c, e in core_module.match_steps(order, controls)[0])
                   for order in (steps, steps[::-1])]
        self.assertEqual(matched[0], matched[1])

    def test_the_default_microphone_is_named_or_blank(self):
        query = voice.sounddevice.query_devices
        self.addCleanup(setattr, voice.sounddevice, "query_devices", query)
        windows = mock.patch.object(voice.devices, "windows_default", return_value="")
        windows.start()  # Windows has no answer, so PortAudio's is used
        self.addCleanup(windows.stop)
        voice.sounddevice.query_devices = lambda **_: {"name": "Desk mic"}
        self.assertEqual(voice.default_microphone(), "Desk mic")

        def none(**_):
            raise voice.sounddevice.PortAudioError("no input device")
        voice.sounddevice.query_devices = none
        self.assertEqual(voice.default_microphone(), "")

    def vrcx_database(self, folder):
        path = os.path.join(folder, "VRCX.sqlite3")
        db = sqlite3.connect(path)
        db.execute("create table cache_avatar (id, created_at, updated_at, thumbnail_image_url)")
        db.execute("insert into cache_avatar values (?, '2025-01-02', null, '')", (AVATAR,))
        db.commit()
        db.close()
        return path

    def pretend_vrcx(self):
        self.addCleanup(setattr, vrchat, "VRCX_FOLDER", vrchat.VRCX_FOLDER)
        vrchat.VRCX_FOLDER = os.path.join(self.folder, "VRCX")
        os.makedirs(vrchat.VRCX_FOLDER)
        return vrchat.VRCX_FOLDER

    def test_vrcx_is_only_read_once_allowed(self):
        path = self.vrcx_database(self.pretend_vrcx())
        self.assertIsNone(self.core.vrcx())
        self.assertEqual(vrchat.upload_dates(self.core.vrcx()), {})
        self.core.settings["use_vrcx"] = True
        self.assertEqual(self.core.vrcx(), path)
        self.assertEqual(vrchat.upload_dates(path), {AVATAR: ("2025-01-02", "")})

    def test_a_moved_vrcx_database_is_found_or_chosen(self):
        folder = self.pretend_vrcx()
        elsewhere = os.path.join(self.folder, "elsewhere")
        os.makedirs(elsewhere)
        path = self.vrcx_database(elsewhere)
        self.assertIsNone(vrchat.find_vrcx())
        with open(os.path.join(folder, "VRCX.json"), "w") as handle:
            json.dump({"VRCX_DatabaseLocation": path}, handle)
        self.assertEqual(vrchat.find_vrcx(), path)
        self.assertTrue(vrchat.is_vrcx_database(path))
        self.assertFalse(vrchat.is_vrcx_database(os.path.join(folder, "VRCX.json")))

    def test_avatar_files_are_only_changed_once_allowed(self):
        path = os.path.join(self.folder, AVATAR + ".json")
        with open(path, encoding="utf-8") as handle:
            text = handle.read().replace("parameters/Toggle/ACCESSORIES", "parameters/Toggle/#F00ACCESSORIES")
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(text)
        self.core.switch(AVATAR, fresh=True)
        with open(path, encoding="utf-8") as handle:
            self.assertEqual(handle.read(), text)
        self.assertIn("Permissions", self.core.reload_notice)
        app.Api(self.core).set_setting("fix_files", True)
        with open(path, encoding="utf-8") as handle:
            self.assertNotIn("#", handle.read())
        self.assertNotIn("Permissions", self.core.reload_notice)

    def test_dragged_widths_are_kept_and_nonsense_dropped(self):
        api = app.Api(self.core)
        self.assertTrue(api.set_setting("widths", {"nav": 260, "editLeft": 5000, "x": "wide"}))
        self.assertEqual(self.core.settings["widths"], {"nav": 260})
        self.assertFalse(api.set_setting("widths", "wide"))

    def test_activity_can_be_cleared(self):
        self.core.note("something")
        app.Api(self.core).clear_log()
        self.assertEqual(self.core.log, [])

    def osc_file(self, name, text, account="usr_1"):
        path = os.path.join(self.folder, "OSC", account, "Avatars", name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(text)
        return path

    HASHED = ('{"id":"avtr_1","name":"A","parameters":[{"name":"x","input":'
              '{"address":"/avatar/parameters/#a","type":"Bool"}}]}')

    def test_only_avatar_files_are_repaired_and_originals_are_never_overwritten(self):
        keep = os.path.join(self.folder, "keep")
        self.assertFalse(vrchat.unblock(self.osc_file("notes.json", '{"address":"apt #1"}'), keep))
        self.assertFalse(vrchat.unblock(self.osc_file("avtr_2.json", '{"address":"/avatar/parameters/#a"}'), keep))
        path = self.osc_file("avtr_1.json", self.HASHED)
        self.assertTrue(vrchat.unblock(path, keep))
        self.osc_file("avtr_1.json", self.HASHED.replace('"A"', '"B"'))
        self.assertTrue(vrchat.unblock(path, keep))
        saved = vrchat.backup_path(path, keep)
        with open(saved, encoding="utf-8") as first, open(saved + ".1", encoding="utf-8") as second:
            self.assertEqual((first.read(), second.read()), (self.HASHED, self.HASHED.replace('"A"', '"B"')))

    @unittest.skipUnless(os.name == "nt", "junctions are a Windows thing")
    def test_a_linked_folder_is_not_followed(self):
        outside = os.path.join(self.folder, "outside")
        os.makedirs(outside)
        with open(os.path.join(outside, "avtr_1.json"), "w") as handle:
            handle.write(self.HASHED)
        os.makedirs(os.path.join(self.folder, "OSC", "usr_2"))
        link = os.path.join(self.folder, "OSC", "usr_2", "Avatars")
        subprocess.run(["cmd", "/c", "mklink", "/J", link, outside], check=True, capture_output=True)
        self.addCleanup(os.rmdir, link)
        self.assertFalse(vrchat.unblock(os.path.join(link, "avtr_1.json"), os.path.join(self.folder, "keep")))

    def test_taking_permission_back_stops_the_repair(self):
        paths = [self.osc_file(f"avtr_{n}.json", self.HASHED) for n in (1, 2)]
        self.addCleanup(setattr, vrchat, "all_avatar_files", vrchat.all_avatar_files)
        self.addCleanup(setattr, vrchat, "unblock", vrchat.unblock)
        done = []

        def once(path, backups):
            done.append(path)
            self.core.settings["fix_files"] = False
            return True
        vrchat.all_avatar_files, vrchat.unblock = lambda: paths, once
        self.core.settings["fix_files"] = True
        self.core.repair_all()
        self.assertEqual(done, paths[:1])

    def test_only_a_real_true_grants_permission(self):
        folder = os.path.join(self.folder, "odd")
        os.makedirs(folder)
        with open(os.path.join(folder, "settings.json"), "w") as handle:
            json.dump({"fix_files": "false", "use_vrcx": 1, "wake": "robot"}, handle)
        settings = core_module.Core(folder, FakeSender()).settings
        self.assertEqual((settings["fix_files"], settings["use_vrcx"], settings["wake"]), (False, False, "robot"))

    def test_pictures_only_come_from_vrchat(self):
        self.assertTrue(vrchat.vrchat_address("https://files.vrchat.cloud/x"))
        for url in ["http://files.vrchat.cloud/x", "https://evil.example/x",
                    "https://files.vrchat.cloud.evil.example/x", "file:///c:/x"]:
            self.assertFalse(vrchat.vrchat_address(url), url)

    def test_numbers_that_are_not_numbers_are_dropped(self):
        self.assertIsNone(vrchat.decode(vrchat.encode("/a", float("nan"), "Float")))

    def test_microphone_trouble_does_not_break_the_app(self):
        for name in ("query_hostapis", "query_devices"):
            self.addCleanup(setattr, voice.sounddevice, name, getattr(voice.sounddevice, name))

        def broken(*_, **__):
            raise voice.sounddevice.PortAudioError("gone")
        voice.sounddevice.query_hostapis = broken
        self.assertEqual(voice.microphones(), [])
        voice.sounddevice.query_devices = lambda *_, **__: []
        with self.assertRaises(RuntimeError):  # not a silent switch to another one
            voice._device("My headset")
        self.assertIsNone(voice._device(""))

    def test_readings_are_only_for_the_worn_avatar(self):
        address = self.core.controls[0]["address"]
        self.core.values[address] = True
        self.assertEqual(self.core.readings(AVATAR), {address: True})
        self.assertIsNone(self.core.readings("avtr_00000000-0000-0000-0000-000000000002"))

    def test_choices_read_like_words(self):
        for path, wanted in [("ShF_AOIntensity", "Shadow Field AO Intensity"),
                             ("VF_ab8SEODi_Contact Shadow/Quality", "Contact Shadow \u203a Quality"),
                             ("VF_a1b2c3D4_Tail/Depth/Merged", "Tail \u203a Depth \u203a Merged"),
                             ("VirtualLens2 AFModeF", "VirtualLens2 AF Mode F"),
                             ("FT/v2/JawXNegative", "FT \u203a V2 \u203a Jaw X Negative"),
                             ("Go/Jump&Fall", "Go \u203a Jump & Fall"),
                             ("Toggle/TOP Menu/Dress", "Top \u203a Dress")]:
            self.assertEqual(names.choice_label(path), wanted)

    def test_saving_while_the_file_is_being_read(self):
        path = self.core.setup_path(AVATAR)
        self.core.save_setup(AVATAR, self.editor_rows())
        stop, failures = threading.Event(), []

        def reader():
            while not stop.is_set():
                try:
                    self.core.saved_controls(AVATAR)
                except Exception as error:  # noqa: BLE001
                    failures.append(error)
        thread = threading.Thread(target=reader)
        thread.start()
        try:
            for _ in range(60):
                self.assertTrue(self.core.save_setup(AVATAR, self.editor_rows()))
        finally:
            stop.set()
            thread.join()
        self.assertEqual(failures, [])
        self.assertFalse(os.path.exists(path + ".damaged"))

    def test_other_words_cannot_reverse_a_command(self):
        self.core.controls[0]["also"] = ["glasses off"]
        self.assertNotIn("glasses off", commands.table(self.core.controls)[0])

    def test_labels_never_show_parameter_paths(self):
        self.assertEqual(names.describe("Toggle/TOP Menu/Mini Dress"), "Top \u203a Mini Dress")
        self.assertEqual(names.describe("VF34_VF12_Feet/Anklet"), "Feet \u203a Anklet")

    def add_avatar(self, number, name):
        avatar_id = f"avtr_00000000-0000-0000-0000-00000000000{number}"
        path = os.path.join(self.folder, avatar_id + ".json")
        with open(path, "w") as handle:
            json.dump({"id": avatar_id, "name": name, "parameters": []}, handle)
        self.core.files[avatar_id] = path
        return avatar_id

    def test_only_named_avatars_can_be_worn_by_voice(self):
        other = self.add_avatar(2, "Fox Two")
        self.assertFalse(self.core.hear("computer wear fox two"))
        self.assertEqual(self.core.set_voice_name(other, "fox two"), "")
        self.assertIn("computer wear fox two", self.core.vocabulary())
        self.assertTrue(self.core.hear("computer wear fox two"))
        self.assertEqual(self.core.sender.sent, [("/avatar/change", other, "String")])

    def test_switch_back_returns_to_the_last_avatar(self):
        other = self.add_avatar(2, "Two")
        self.core.switch(other, fresh=True)
        self.assertTrue(self.core.hear("computer switch back"))
        self.assertEqual(self.core.sender.sent, [("/avatar/change", AVATAR, "String")])

    def test_a_refused_switch_is_reported(self):
        other = self.add_avatar(2, "Two")
        self.core.wear(other)
        self.core.check_pending()
        self.assertEqual(self.core.notice, "")
        self.core.pending["until"] = time.monotonic() - 1
        self.core.check_pending()
        self.assertIn("didn't switch", self.core.notice)

    def test_shared_voice_names_do_nothing(self):
        one, two = self.add_avatar(2, "Two"), self.add_avatar(3, "Three")
        self.core.set_voice_name(one, "dress up")
        self.assertIn("skips both", self.core.set_voice_name(two, "dress up"))
        self.assertFalse(self.core.hear("computer wear dress up"))

    def test_hash_addresses_are_fixed_and_backed_up(self):
        path = os.path.join(self.folder, "usr_1", "Avatars", "avtr_1.json")
        os.makedirs(os.path.dirname(path))
        original = ('\ufeff{"id":"avtr_1","name":"A #1","parameters":[{"name":"T/<#F00>/X","input":'
                    '{"address": "/avatar/parameters/T/#F00/X","type":"Bool"}}]}').encode("utf-8")
        with open(path, "wb") as handle:
            handle.write(original)
        backups = os.path.join(self.folder, "keep")
        self.assertTrue(vrchat.unblock(path, backups))
        with open(path, "rb") as handle:
            self.assertEqual(handle.read(), original.replace(b"parameters/T/#F00", b"parameters/T/F00"))
        with open(vrchat.backup_path(path, backups), "rb") as handle:
            self.assertEqual(handle.read(), original)
        self.assertFalse(vrchat.unblock(path, backups))  # nothing left to do
        with open(path, "wb") as handle:
            handle.write(original[:-20])  # still being written
        self.assertFalse(vrchat.unblock(path, backups))

    def test_every_toggle_is_found_and_grouped_on_any_avatar(self):
        def p(name, kind="Bool"):
            return {"param": name, "address": "/a/" + name, "type": kind}
        found = discover.toggles([
            p("VF12_Feet/Anklet"), p("VF34_VF12_Feet/Anklet"), p("Hat"),
            p("APS_HideBody"), p("APS_AllowGrab"), p("APS_LockHandle"), p("APS_HandR"),
            p("VF_aaaaaaaa_Pocket"), p("VF_bbbbbbbb_Pocket"),
            p("Toggle/TOP Menu/Dress"), p("Go/Jump"), p("tail_IsGrabbed"), p("VF34_SyncData1"),
            p("Outfit", "Int"), p("Viseme", "Int")])
        self.assertEqual([(c["menu"], c["name"]) for c in found], [
            ("Top", "Dress"), ("APS", "Hide Body"), ("APS", "Allow Grab"), ("APS", "Lock Handle"),
            ("Feet", "Anklet"), ("Other", "Hat"), ("Other", "Pocket"), ("Other", "Pocket 2")])
        self.assertEqual(found[4]["param"], "VF12_Feet/Anklet")

    def test_shared_names_can_be_said_with_their_menu(self):
        dress = [c for c in self.core.controls if c["name"] == "Dress"][0]
        twin = dict(dress, menu="Spare")
        found = commands.table([dress, twin])[0]
        self.assertNotIn("dress on", found)
        self.assertIs(found["spare dress on"][0], twin)
        self.assertIs(found["top dress on"][0], dress)

    def test_colour_tags_are_not_part_of_names(self):
        path = "Toggle/-color=#00AAFF-Clothes--color- Menu/Heels"
        self.assertEqual((names.menu_of(path), names.clean(path)), ("Clothes", "Heels"))
        self.assertEqual(names.describe(path), "Clothes \u203a Heels")

    def test_silence_from_vrchat_is_reported(self):
        address = self.core.controls[0]["address"]
        self.core.values[address] = False
        self.core.hear("computer glasses on")
        name, _ = self.core.awaiting[address]
        self.core.awaiting[address] = (name, time.monotonic() - 1)
        self.core.check_pending()
        self.assertIn("didn't respond to Glasses", self.core.notice)
        self.core.values[address] = False
        self.core.hear("computer glasses on")
        self.core.on_message(address, True)  # the echo
        self.assertEqual((self.core.awaiting, self.core.notice), ({}, ""))

    def test_saving_keeps_names(self):
        edited = [dict(c) for c in self.core.controls]
        edited[0].update(name="Specs", also=["goggles", " "])
        edited[1]["use"] = False
        self.assertTrue(self.core.save_setup(AVATAR, edited))
        self.core.switch(AVATAR)
        self.assertTrue(self.core.hear("computer goggles on"))
        self.assertFalse(self.core.hear("computer heels on"))
        self.assertEqual(self.core.labels, {"Toggle/ACCESSORIES Menu/Glasses": "Specs"})


class GameCommands(unittest.TestCase):
    """Camera, chatbox, size, mute, safe mode and automatic presets."""

    def setUp(self):
        self.folder = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.folder)
        self.core = fake_core(self.folder)
        self.game = self.core.game
        self.now = 1000.0
        self.game.clock = lambda: self.now
        self.game.later = lambda delay, action: action()
        self.core.loaded_at = float("-inf")

    def say(self, words):
        self.core.sender.sent.clear()
        self.now += 10
        return self.core.hear("computer " + words)

    def sent(self, address):
        return [(v, k) for a, v, k in self.core.sender.sent if a == address]

    def report(self, state, value):
        self.core.on_message("/avatar/parameters/" + state, value)

    def test_a_photo_with_the_camera_closed_says_why(self):
        self.core.on_message("/usercamera/Mode", 0)
        self.assertFalse(self.say("take a photo"))
        self.assertIn("Open it in VRChat", self.core.log[0]["result"])
        self.assertEqual(self.sent("/usercamera/Mode"), [])

    def test_a_photo_never_changes_the_camera_mode(self):
        for mode in (None, 2):
            if mode:
                self.core.on_message("/usercamera/Mode", mode)
            self.assertTrue(self.say("timed photo"))
            self.assertEqual(self.sent("/usercamera/Mode"), [])
            self.assertEqual(self.sent("/usercamera/CaptureDelayed"), [(False, "Bool"), (True, "Bool"), (False, "Bool")])

    def test_there_is_no_open_camera(self):
        self.assertFalse(self.say("open camera"))
        self.assertEqual(self.core.sender.sent, [])

    def test_undo_steps_the_zoom_back(self):
        self.core.on_message("/usercamera/Zoom", 45.0)
        self.say("zoom in")
        self.say("zoom in")
        self.say("undo")
        self.assertEqual(self.sent("/usercamera/Zoom"), [(60.0, "Float")])
        self.say("undo")
        self.assertEqual(self.sent("/usercamera/Zoom"), [(45.0, "Float")])

    def test_undo_puts_a_camera_switch_back(self):
        self.core.apply_poll((AVATAR, {"/usercamera/GreenScreen": False}), time.monotonic() + 1,
                             self.core.generation)
        self.say("green screen on")
        self.say("undo")
        self.assertEqual(self.sent("/usercamera/GreenScreen"), [(False, "Bool")])

    def test_undo_takes_back_a_camera_change_not_an_older_toggle(self):
        heels = self.core.controls[1]
        self.core.on_message(heels["address"], False)
        self.say("heels on")
        for words in ("zoom in", "look at me on", "take a photo", "close camera"):
            self.say(words)  # nothing to go back to: the camera hasn't been heard from
            self.say("undo")
            self.assertEqual(self.core.sender.sent, [], words)
            self.assertIn("Can't undo", self.core.log[0]["result"], words)
        self.say("undo")
        self.assertEqual(self.sent(heels["address"]), [(False, "Bool")])

    def test_a_closed_cameras_zoom_is_ignored(self):
        self.core.apply_poll((AVATAR, {"/usercamera/Zoom": "NaN"}), time.monotonic() + 1, self.core.generation)
        self.say("zoom in")
        self.assertEqual(self.sent("/usercamera/Zoom"), [(60.0, "Float")])

    def test_undo_mute_and_chat(self):
        self.report("MuteSelf", True)
        self.say("unmute")
        self.report("MuteSelf", False)
        self.say("undo")
        self.assertEqual(self.sent("/input/Voice"), [(0, "Int"), (1, "Int"), (0, "Int")])
        app.Api(self.core).send_chat("hello")
        self.say("undo")
        self.assertEqual(self.sent("/chatbox/input"), [(("", False), "Chat")])

    def test_the_poll_reads_the_camera(self):
        tree = {"FULL_PATH": "/", "CONTENTS": {
            "avatar": {"FULL_PATH": "/avatar", "CONTENTS": {
                "change": {"FULL_PATH": "/avatar/change", "VALUE": [AVATAR]}}},
            "usercamera": {"FULL_PATH": "/usercamera", "CONTENTS": {
                "Zoom": {"FULL_PATH": "/usercamera/Zoom", "VALUE": [60.0]}}},
            "input": {"FULL_PATH": "/input", "CONTENTS": {
                "Jump": {"FULL_PATH": "/input/Jump", "VALUE": [False]}}}}}
        game = mock.Mock(info={"name": "VRChat.exe"}, pid=1)
        port = mock.Mock(pid=1, status=vrchat.psutil.CONN_LISTEN, laddr=mock.Mock(port=1234))
        opener = mock.Mock()
        opener.open.return_value = io.BytesIO(json.dumps(tree).encode())
        with mock.patch.object(vrchat.psutil, "process_iter", return_value=[game]), \
                mock.patch.object(vrchat.psutil, "net_connections", return_value=[port]), \
                mock.patch.object(vrchat.urllib.request, "build_opener", return_value=opener):
            self.assertEqual(vrchat.query_game(), (AVATAR, {"/usercamera/Zoom": 60.0}))

    def test_camera_settings(self):
        self.say("zoom fifty")
        self.assertEqual(self.sent("/usercamera/Zoom"), [(50.0, "Float")])
        self.say("zoom in")
        self.assertEqual(self.sent("/usercamera/Zoom"), [(65.0, "Float")])
        self.say("zoom max")
        self.say("zoom in")
        self.assertEqual(self.sent("/usercamera/Zoom"), [(150.0, "Float")])
        self.assertFalse(self.say("zoom five"))  # below what the camera allows
        self.say("green screen on")
        self.assertEqual(self.sent("/usercamera/GreenScreen"), [(True, "Bool")])
        self.say("hide players")
        self.assertEqual(self.sent("/usercamera/RemotePlayer"), [(False, "Bool")])

    def test_size(self):
        for words, metres in [("size fifty meters", 50.0), ("size one and a half meters", 1.5), ("size one point two", 1.2),
                              ("size half a meter", 0.5), ("size two meters", 2.0),
                              ("size one meter", 1.0), ("size one hundred meters", 100.0)]:
            self.assertTrue(self.say(words), words)
            self.assertEqual(self.sent("/avatar/eyeheight"), [(metres, "Float")], words)

    def test_bigger_smaller_and_back(self):
        self.assertFalse(self.say("get bigger"))  # height not known yet
        self.core.on_message("/avatar/eyeheight", 1.6)
        self.say("get bigger")
        self.assertEqual(self.sent("/avatar/eyeheight"), [(2.0, "Float")])
        self.say("get smaller")
        self.say("size five meters")
        self.say("reset size")
        self.assertEqual(self.sent("/avatar/eyeheight"), [(1.6, "Float")])

    def test_undo_puts_your_size_back(self):
        self.core.on_message("/avatar/eyeheight", 1.6)
        self.say("size three meters")
        self.say("undo")
        self.assertEqual(self.sent("/avatar/eyeheight"), [(1.6, "Float")])

    def test_a_world_can_forbid_resizing(self):
        self.core.on_message("/avatar/eyeheightscalingallowed", False)
        self.assertFalse(self.say("size two meters"))
        self.assertEqual(self.sent("/avatar/eyeheight"), [])
        self.assertIn("doesn't allow", self.core.log[0]["result"])

    def test_height_also_comes_from_the_poll(self):
        self.core.apply_poll((AVATAR, {"/avatar/eyeheight": 2.0}), time.monotonic() + 1, self.core.generation)
        self.say("get smaller")
        self.assertEqual(self.sent("/avatar/eyeheight"), [(1.6, "Float")])

    def test_mute_only_presses_when_something_must_change(self):
        self.assertFalse(self.say("unmute"))  # not known yet: pressing could mute you
        self.assertEqual(self.sent("/input/Voice"), [])
        self.report("MuteSelf", True)
        self.assertFalse(self.say("mute"))
        self.assertEqual(self.sent("/input/Voice"), [])
        self.assertTrue(self.say("unmute"))
        self.assertEqual(self.sent("/input/Voice"), [(0, "Int"), (1, "Int"), (0, "Int")])

    def test_mute_said_twice_quickly_presses_once(self):
        self.report("MuteSelf", True)
        self.say("unmute")
        self.core.sender.sent.clear()
        self.assertFalse(self.core.hear("computer unmute"))  # VRChat hasn't answered yet
        self.assertEqual(self.sent("/input/Voice"), [])

    def test_an_old_answer_does_not_invite_a_second_press(self):
        self.report("MuteSelf", True)
        self.say("unmute")
        self.report("MuteSelf", True)  # asked before VRChat had unmuted
        self.core.sender.sent.clear()
        self.assertFalse(self.core.hear("computer unmute"))
        self.assertEqual(self.sent("/input/Voice"), [])

    # ---------- found in review ----------
    def test_mute_twice_while_vrchat_is_slow_presses_once(self):
        self.report("MuteSelf", False)
        self.say("mute")
        self.core.sender.sent.clear()
        self.now += 2  # updates arrive by poll, and it hasn't come yet
        self.assertFalse(self.core.hear("computer mute"))
        self.assertEqual(self.sent("/input/Voice"), [])

    def test_mute_with_no_answer_stops_pressing(self):
        self.report("MuteSelf", False)
        self.say("mute")
        self.assertFalse(self.say("mute"))  # long after, and nothing was heard
        self.assertEqual(self.sent("/input/Voice"), [])
        self.assertIn("Can't tell", self.core.log[0]["result"])
        self.report("MuteSelf", False)
        self.assertTrue(self.say("mute"))

    def test_a_failed_save_changes_nothing(self):
        api = app.Api(self.core)
        api.save_chat([{"say": "hello", "text": "Old"}], True)

        def full(path, value):
            raise OSError("disk full")
        self.game.save_file = full
        for change in (lambda: api.save_chat([{"say": "hello", "text": "New"}], True),
                       lambda: api.set_group("moves", True), lambda: api.set_auto("afk", "x", "", False)):
            self.assertRaises(OSError, change)
        self.say("say hello")
        self.assertEqual(self.sent("/chatbox/input"), [(("Old", True), "Chat")])
        self.assertFalse(self.game.on("moves"))
        self.assertEqual(self.game.settings["auto"]["afk"]["start"], "")

    def test_the_first_report_on_a_new_avatar_is_not_a_change(self):
        glasses, _ = self.sleepy()
        self.core.switch(AVATAR, fresh=True)
        self.core.loaded_at = float("-inf")
        self.core.presets = [{"name": "sleepy", "also": [], "steps": [{"param": glasses["param"], "value": True}]}]
        self.core.sender.sent.clear()
        self.assertFalse(self.say("unmute"))
        self.report("AFK", True)
        self.assertEqual(self.sent(glasses["address"]), [])

    def test_one_poll_gives_the_same_result_in_any_order(self):
        glasses, _ = self.sleepy()
        for order in (1, -1):
            self.core.on_message(glasses["address"], False)
            self.report("AFK", False)
            news = [("/avatar/parameters/AFK", True), (glasses["address"], True)][::order]
            self.core.apply_poll((AVATAR, dict(news)), time.monotonic() + 1, self.core.generation)
            self.core.sender.sent.clear()
            self.report("AFK", False)
            self.assertEqual(self.sent(glasses["address"]), [], order)

    def test_put_back_leaves_what_you_changed_back_and_forth(self):
        glasses, heels = self.sleepy()
        self.report("AFK", True)
        self.core.set_control(glasses, False)
        self.core.set_control(glasses, True)
        self.core.on_message(heels["address"], False)  # changed in VRChat's own menu
        self.core.on_message(heels["address"], True)
        self.core.sender.sent.clear()
        self.report("AFK", False)
        self.assertEqual(self.core.sender.sent, [])

    def test_a_slider_echo_does_not_stop_it_being_put_back(self):
        tone = self.core.controls[4]
        self.core.presets = [{"name": "sleepy", "also": [], "steps": [{"param": tone["param"], "value": 0.7}]}]
        self.core.on_message(tone["address"], 0.2)
        app.Api(self.core).set_auto("afk", "sleepy", "", True)
        self.report("AFK", False)
        self.report("AFK", True)
        self.core.on_message(tone["address"], 0.699999988)  # VRChat's numbers are less exact
        self.core.sender.sent.clear()
        self.report("AFK", False)
        self.assertEqual(self.sent(tone["address"]), [(0.2, "Float")])

    def test_an_automatic_preset_stays_out_of_your_last_undo(self):
        glasses, heels = self.sleepy()
        dress = self.core.controls[3]
        self.core.on_message(dress["address"], True)
        self.core.set_control(self.core.controls[2], True)
        self.core.on_message(self.core.controls[2]["address"], False)
        self.core.set_control(self.core.controls[2], True)
        self.report("AFK", True)
        self.core.on_message(dress["address"], False)  # the avatar reacts to the preset
        self.core.sender.sent.clear()
        self.core.undo()
        self.assertEqual(self.sent(dress["address"]), [])

    def test_undo_after_a_first_resize_does_not_undo_something_older(self):
        heels = self.core.controls[1]
        self.core.on_message(heels["address"], False)
        self.say("heels on")
        self.say("size two meters")
        self.say("undo")
        self.assertEqual(self.core.sender.sent, [])
        self.assertIn("your size", self.core.log[0]["result"])

    def test_vrchat_closing_forgets_your_size(self):
        self.core.on_message("/avatar/eyeheight", 1.6)
        self.say("size two meters")
        self.core.game_presence(True)
        for _ in range(3):
            self.core.game_presence(False)
        self.assertEqual((self.game.live()["height"], self.core.history), (None, []))

    def test_an_automatic_rule_needs_the_exact_preset(self):
        glasses, _ = self.sleepy(start="Outfit two")
        self.core.presets[0]["name"] = "Outfit 2"
        self.report("AFK", True)
        self.assertEqual(self.sent(glasses["address"]), [])

    def test_in_stay_mode_a_phrase_with_the_wake_word_is_not_a_built_in(self):
        self.report("MuteSelf", True)
        self.core.presets = [{"name": "computer unmute", "also": [], "steps": [
            {"param": self.core.controls[0]["param"], "value": True}]}]
        self.core.settings["mode"] = "stay"
        self.say("heels")  # wakes it
        self.core.sender.sent.clear()
        self.core.hear("computer unmute")
        self.assertEqual(self.sent("/input/Voice"), [])

    def test_saving_the_same_phrases_does_not_restart_listening(self):
        api = app.Api(self.core)
        api.save_chat([{"say": "hello", "text": "Hi"}], True)
        before = self.core.version
        api.save_chat([{"say": "hello", "text": "Hi"}, {"say": "", "text": ""}], True)
        self.assertEqual(self.core.version, before)

    def test_a_poll_from_before_you_muted_is_ignored(self):
        self.report("MuteSelf", False)
        started = self.now + 5
        self.say("mute")
        self.core.apply_poll((AVATAR, {actions.MUTE: False}), started, self.core.generation)
        self.assertFalse(self.say("mute"))  # still no real answer: don't press again
        self.assertEqual(self.sent("/input/Voice"), [])

    def test_a_poll_can_confirm_a_mute(self):
        self.report("MuteSelf", False)
        self.say("mute")
        self.core.apply_poll((AVATAR, {actions.MUTE: True}), self.now + 1, self.core.generation)
        self.assertNotIn(actions.MUTE, self.core.awaiting)

    def test_two_rules_in_one_poll_do_not_depend_on_order(self):
        glasses, _ = self.sleepy()
        app.Api(self.core).set_auto("sit", "sleepy", "", True)
        results = []
        for order in (1, -1):
            self.core.on_message(glasses["address"], False)
            self.report("Seated", False)
            self.report("AFK", False)
            self.report("Seated", True)  # glasses on, to be taken off when you stand
            news = [("/avatar/parameters/AFK", True), ("/avatar/parameters/Seated", False)][::order]
            self.core.apply_poll((AVATAR, dict(news)), time.monotonic() + 1, self.core.generation)
            results.append(self.core.values[glasses["address"]])
        self.assertEqual(results, [True, True])

    def test_a_one_percent_adjustment_is_yours_to_keep(self):
        tone = self.core.controls[4]
        self.core.presets = [{"name": "sleepy", "also": [], "steps": [{"param": tone["param"], "value": 0.7}]}]
        self.core.on_message(tone["address"], 0.2)
        app.Api(self.core).set_auto("afk", "sleepy", "", True)
        self.report("AFK", False)
        self.report("AFK", True)
        self.core.on_message(tone["address"], 0.7099999785)
        self.core.sender.sent.clear()
        self.report("AFK", False)
        self.assertEqual(self.sent(tone["address"]), [])

    def test_two_presets_with_one_name_run_neither(self):
        glasses, _ = self.sleepy()
        self.core.presets.append(dict(self.core.presets[0]))
        self.report("AFK", True)
        self.assertEqual(self.sent(glasses["address"]), [])
        self.assertIn("neither ran", self.core.log[0]["result"])

    def test_the_window_does_not_claim_a_state_it_hasnt_heard(self):
        self.report("MuteSelf", True)
        self.core.switch(AVATAR, fresh=True)
        self.assertEqual(self.game.live()["states"], {})

    def test_vrchat_closing_forgets_a_resize_of_unknown_height(self):
        self.say("size two meters")
        self.core.game_presence(True)
        for _ in range(3):
            self.core.game_presence(False)
        self.assertEqual(self.core.history, [])

    def test_safe_mode(self):
        for words in ("panic", "safe mode"):
            self.say(words)
            self.assertEqual(self.sent("/input/PanicButton"), [(0, "Int"), (1, "Int"), (0, "Int")])

    def test_moving_is_off_until_you_switch_it_on(self):
        self.assertFalse(self.say("jump"))
        self.assertNotIn("computer jump", self.core.vocabulary())
        app.Api(self.core).set_group("moves", True)
        self.assertIn("computer jump", self.core.vocabulary())
        self.say("turn left")
        self.assertTrue(self.sent("/input/ComfortLeft"))

    def test_switching_a_group_off_stops_its_words(self):
        app.Api(self.core).set_group("camera", False)
        self.assertNotIn("computer take a photo", self.core.vocabulary())
        self.assertFalse(self.say("take a photo"))
        app.Api(self.core).game_press("take a photo")  # the button still works
        self.assertTrue(self.sent("/usercamera/Capture"))

    def test_your_own_toggles_and_presets_win(self):
        glasses = self.core.controls[0]
        glasses["name"] = "Panic"
        self.core.presets = [{"name": "take a photo", "also": [], "steps": [
            {"param": self.core.controls[1]["param"], "value": True}]}]
        self.say("panic")
        self.assertEqual(self.sent("/input/PanicButton"), [])
        self.assertTrue(self.sent(glasses["address"]) or self.core.log)
        self.say("take a photo")
        self.assertEqual(self.sent("/usercamera/Capture"), [])
        self.assertTrue(self.sent(self.core.controls[1]["address"]))
        groups = {g["key"]: g for g in app.Api(self.core).game_page()["groups"]}
        self.assertTrue(groups["safe"]["commands"][0]["taken"])

    def test_a_name_two_things_share_stays_silent(self):
        for control in self.core.controls[:2]:
            control.update(name="Panic", menu="Same")
        self.assertFalse(self.say("panic"))
        self.assertEqual(self.core.sender.sent, [])

    def test_commands_work_without_an_avatar(self):
        self.core.avatar, self.core.controls, self.core.presets = None, [], []
        self.assertTrue(self.say("panic"))

    def test_chatbox(self):
        api = app.Api(self.core)
        rows = api.save_chat([{"say": "brb", "text": "Be right back!"},
                              {"say": "", "text": "Hello there"}], True)
        self.assertEqual([r["problem"] for r in rows], ["", ""])
        self.assertIn("computer say brb", self.core.vocabulary())
        self.assertTrue(self.say("say brb"))
        self.assertEqual(self.sent("/chatbox/input"), [(("Be right back!", True), "Chat")])
        self.assertTrue(self.say("say hello there"))
        self.say("clear chatbox")
        self.assertEqual(self.sent("/chatbox/input"), [(("", False), "Chat")])
        self.assertEqual(core_module.Core(self.core.data, FakeSender()).game.settings["chat"],
                         [{"say": "brb", "text": "Be right back!"}, {"say": "", "text": "Hello there"}])

    def test_chatbox_keeps_to_vrchats_limits(self):
        api = app.Api(self.core)
        api.send_chat("x" * 500)
        self.assertEqual(len(self.sent("/chatbox/input")[0][0][0]), 144)
        self.core.sender.sent.clear()
        api.send_chat("again")  # too soon
        self.assertEqual(self.core.sender.sent, [])
        self.now += 2
        api.send_chat("\n".join("abcdefghijkl"))
        self.assertEqual(self.sent("/chatbox/input")[0][0][0].count("\n"), 8)

    def test_chat_message_on_the_wire(self):
        packet = vrchat.encode("/chatbox/input", ("Hi", True), "Chat")
        self.assertEqual(packet, b"/chatbox/input\0\0,sTT\0\0\0\0Hi\0\0")
        self.assertIn(b",sTF\0", vrchat.encode("/chatbox/input", ("Hi", False), "Chat"))

    def test_two_messages_on_one_phrase_say_neither(self):
        rows = app.Api(self.core).save_chat([{"say": "brb", "text": "One"}, {"say": "BRB", "text": "Two"}], True)
        self.assertTrue(all("skips both" in r["problem"] for r in rows))
        self.assertFalse(self.say("say brb"))

    def sleepy(self, start="sleepy", end="", restore=True):
        glasses, heels = self.core.controls[0], self.core.controls[1]
        self.core.presets = [{"name": "sleepy", "also": [], "steps": [
            {"param": glasses["param"], "value": True}, {"param": heels["param"], "value": True}]}]
        self.core.on_message(glasses["address"], False)
        self.core.on_message(heels["address"], False)
        app.Api(self.core).set_auto("afk", start, end, restore)
        self.report("AFK", False)
        self.core.sender.sent.clear()
        return glasses, heels

    def test_going_afk_runs_a_preset_and_coming_back_puts_things_back(self):
        glasses, heels = self.sleepy()
        self.report("AFK", True)
        self.assertEqual([self.sent(c["address"]) for c in (glasses, heels)], [[(True, "Bool")]] * 2)
        self.core.sender.sent.clear()
        self.report("AFK", True)  # the same news again changes nothing
        self.assertEqual(self.core.sender.sent, [])
        self.core.on_message(heels["address"], False)  # you took them off yourself
        self.report("AFK", False)
        self.assertEqual(self.sent(glasses["address"]), [(False, "Bool")])
        self.assertEqual(self.sent(heels["address"]), [])

    def test_an_automatic_preset_is_not_something_you_undo(self):
        self.sleepy()
        self.report("AFK", True)
        self.assertEqual(self.core.history, [])

    def test_the_first_report_is_not_a_change(self):
        glasses, _ = self.sleepy()
        self.game.gone()
        self.report("AFK", True)
        self.assertEqual(self.sent(glasses["address"]), [])

    def test_an_avatar_loading_is_not_you_going_afk(self):
        glasses, _ = self.sleepy()
        self.core.loaded_at = self.now - 1
        self.report("AFK", True)
        self.assertEqual(self.sent(glasses["address"]), [])

    def test_changing_avatar_forgets_what_to_put_back(self):
        self.sleepy()
        self.report("AFK", True)
        self.core.switch(AVATAR, fresh=True)
        self.core.loaded_at = float("-inf")
        self.core.sender.sent.clear()
        self.report("AFK", False)
        self.assertEqual(self.core.sender.sent, [])

    def test_the_poll_can_start_an_automatic_preset(self):
        glasses, _ = self.sleepy()
        self.core.apply_poll((AVATAR, {"/avatar/parameters/AFK": True}), time.monotonic() + 1, self.core.generation)
        self.assertEqual(self.sent(glasses["address"]), [(True, "Bool")])

    def test_an_end_preset_and_a_missing_one(self):
        glasses, _ = self.sleepy(start="not on this avatar", end="sleepy", restore=False)
        self.report("AFK", True)
        self.assertEqual(self.core.sender.sent, [])
        self.report("AFK", False)
        self.assertEqual(self.sent(glasses["address"]), [(True, "Bool")])

    def test_vrchat_closing_forgets_what_it_said(self):
        self.report("MuteSelf", True)
        self.core.game_presence(True)
        for _ in range(2):  # two slow answers aren't VRChat closing
            self.core.game_presence(False)
        self.assertEqual(self.game.states, {"MuteSelf": True})
        self.core.game_presence(False)
        self.assertEqual(self.game.states, {})

    def test_damaged_settings_fall_back_to_defaults(self):
        clean = actions.clean_settings({"groups": {"camera": "no", "moves": True}, "chat": [1, {"say": 2}],
                                        "sound": "x", "auto": {"afk": {"start": 4, "restore": "yes"}}})
        self.assertEqual(clean["groups"]["camera"], True)
        self.assertEqual(clean["groups"]["moves"], True)
        self.assertEqual((clean["chat"], clean["sound"]), ([], True))
        self.assertEqual(clean["auto"]["afk"], {"start": "", "end": "", "restore": False})
        self.assertEqual(actions.clean_settings(None)["groups"]["moves"], False)

    def test_the_window_can_only_press_built_in_commands(self):
        api = app.Api(self.core)
        self.assertEqual(api.game_press("format the disk"), "")
        self.assertEqual(api.game_number("chat", 1), "")
        self.assertEqual(api.game_number("zoom", "2"), "")
        self.assertEqual(self.core.sender.sent, [])

    def test_reset_size_goes_to_your_default(self):
        api = app.Api(self.core)
        self.core.on_message(actions.HEIGHT, 1.5)
        api.save_height(1.65)
        self.assertEqual(self.sent(actions.HEIGHT), [(1.65, "Float")])
        self.say("size two")
        self.game.new_avatar()
        self.assertTrue(self.say("reset size"))
        self.assertEqual(self.sent(actions.HEIGHT), [(1.65, "Float")])
        again = core_module.Core(self.core.data, FakeSender())
        self.assertEqual(again.game.settings["height"], 1.65)
        for wrong in ("2", True, float("nan"), [1]):
            self.assertEqual(api.save_height(wrong), "That isn't a size")
        self.assertEqual(self.game.settings["height"], 1.65)
        api.save_height(None)
        self.game.new_avatar()
        self.assertFalse(self.say("reset size"))  # as before: nothing to go back to
        self.core.on_message(actions.ALLOWED, False)
        self.assertIn("Saved as your default", api.save_height(1.7))
        self.assertEqual(self.game.settings["height"], 1.7)

    def lines(self):
        return [v for v, _ in self.sent("/chatbox/input")]

    def test_announcing_what_was_done(self):
        api = app.Api(self.core)
        self.core.status["game"] = True
        self.say("glasses on")
        self.assertEqual(self.lines(), [])  # off until switched on
        self.core.on_message("/avatar/parameters/Radial/MATS_Menu/Muscle_Tone", 0.2)
        api.set_announce(True, "", False)
        for words, line in [("glasses off", "Glasses off"), ("muscle tone fifty", "Muscle Tone 50%"),
                            ("undo", "Undid Muscle Tone"), ("size one seventy eight", "Size 1.78 m")]:
            before = len(self.core.history)
            self.say(words)
            self.assertEqual(self.lines(), [(f"🤖 Computer >> {line}", False)], words)
            self.assertLessEqual(len(self.core.history), before + 1)  # not an undo step itself
        api.set_announce(True, "  Tana\n", True)
        self.say("glasses on")
        self.assertEqual(self.lines(), [("🤖 Tana >> Consider it done.", False)])
        self.core.press(AVATAR, self.core.controls[0]["param"], True)  # a click
        self.assertEqual(len(self.lines()), 1)
        self.say("mute")  # couldn't be done
        self.say("panic")
        self.assertEqual(self.lines(), [])
        self.core.status["game"] = self.core.game_seen = False
        self.say("glasses off")
        self.assertEqual(self.lines(), [])

    def test_announcements_dont_flood_or_cover_your_messages(self):
        api = app.Api(self.core)
        self.core.status["game"] = True
        api.save_chat([{"say": "hello", "text": "Hi"}], True)
        api.set_announce(True, "T", False)
        waiting = []
        self.game.later = lambda delay, action: waiting.append(action)
        self.say("glasses on")
        self.now += 1
        self.core.hear("computer glasses off")
        self.core.hear("computer heels on")
        self.assertEqual((self.lines(), len(waiting)), ([("🤖 T >> Glasses on", False)], 1))
        self.now += 2
        waiting.pop()()
        self.assertEqual(self.lines()[1:], [("🤖 T >> Heels on", False)])
        self.core.hear("computer glasses on")
        self.core.hear("computer say hello")  # yours goes out at once and drops the waiting one
        waiting.pop()()
        self.now += 5
        self.core.hear("computer glasses off")
        self.assertEqual(self.lines()[2:], [("Hi", True)])
        self.core.hear("computer undo")
        self.core.hear("computer undo")
        self.core.hear("computer undo")  # reaches the chat message: takes it down, says nothing
        self.assertEqual([line for line, _ in self.lines()[3:] if line], [])

    def test_the_robot_is_sent_as_vrchat_expects(self):
        packet = vrchat.encode("/chatbox/input", ("🤖 T >> Hat on", False), "Chat")
        self.assertIn("🤖 T >> Hat on".encode("utf-8") + b"\0", packet)
        self.assertEqual(len(packet) % 4, 0)

    def test_announcements_read_like_sentences(self):
        for result, line in [("Preset Beach \u2192 5 changes", "Preset Beach"), ("Undo \u2192 Hat", "Undid Hat"),
                             ("Asked VRChat to switch to Pixel", "Switching to Pixel"), ("Jump", "Jump")]:
            self.assertEqual(actions.announcement(result), line)

    def test_preset_names_from_every_avatar(self):
        self.core.save_setup(AVATAR, self.core.controls, [
            {"name": "Sleepy", "also": [], "steps": [{"param": self.core.controls[0]["param"], "value": True}]}])
        self.assertEqual(app.Api(self.core).game_page()["presets"], ["Sleepy"])


class Picking(unittest.TestCase):
    """"Pick it in game": only what you changed after asking is offered."""

    GLASSES = "/avatar/parameters/Toggle/ACCESSORIES_Menu/Glasses"
    HEELS = "/avatar/parameters/Toggle/BOTTOM_Menu/Heels"
    TONE = "/avatar/parameters/Radial/MATS_Menu/Muscle_Tone"

    def setUp(self):
        self.folder = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.folder)
        self.core = fake_core(self.folder)
        self.now = 1000.0
        self.core.clock = lambda: self.now

    def game_says(self, address, value):
        self.core.on_message(address, value)

    def pick(self):
        self.assertEqual(self.core.start_picking(AVATAR), "")

    def found(self):
        return self.core.picked_up(AVATAR)

    def test_only_the_worn_avatar(self):
        self.assertIn("Wear this avatar", self.core.start_picking("avtr_" + "9" * 36))
        self.assertIsNone(self.found())

    def test_a_flip_is_offered_and_earlier_ones_are_not(self):
        self.game_says(self.HEELS, True)
        self.pick()
        self.assertEqual(self.found(), [])
        self.game_says(self.GLASSES, True)
        self.assertEqual(self.found(), [self.GLASSES])

    def test_newest_first_and_listed_once(self):
        self.pick()
        self.game_says(self.GLASSES, True)
        self.game_says(self.HEELS, True)
        self.game_says(self.GLASSES, False)
        self.assertEqual(self.found(), [self.HEELS, self.GLASSES])

    def test_a_repeat_or_slider_jitter_is_not_a_change(self):
        self.game_says(self.GLASSES, True)
        self.game_says(self.TONE, 0.5)
        self.pick()
        self.game_says(self.GLASSES, True)
        self.game_says(self.TONE, 0.501)
        self.assertEqual(self.found(), [])
        self.game_says(self.TONE, 0.8)
        self.assertEqual(self.found(), [self.TONE])

    def test_the_echo_of_what_v2osc_sent_is_not_a_change(self):
        self.game_says(self.GLASSES, False)
        self.pick()
        self.core.hear("computer glasses on")
        self.game_says(self.GLASSES, True)
        self.assertEqual(self.found(), [])

    def test_something_already_changing_is_left_out(self):
        for value in (0.1, 0.3, 0.6):
            self.game_says(self.TONE, value)
            self.now += 0.1
        self.pick()
        self.game_says(self.TONE, 0.9)
        self.game_says(self.GLASSES, True)
        self.assertEqual(self.found(), [self.GLASSES])

    def test_something_that_has_settled_is_offered_again(self):
        for value in (0.1, 0.3, 0.6):
            self.game_says(self.TONE, value)
        self.now += 6
        self.pick()
        self.game_says(self.TONE, 0.9)
        self.assertEqual(self.found(), [self.TONE])

    def test_changes_seen_by_the_poll_count_but_a_first_look_does_not(self):
        self.game_says(self.GLASSES, False)
        self.pick()
        self.now += 1
        self.core.apply_poll((AVATAR, {self.GLASSES: True, self.HEELS: True}), time.monotonic() + 1,
                             self.core.generation)
        self.assertEqual(self.found(), [self.GLASSES])

    def test_a_slider_moved_slowly_still_counts(self):
        self.game_says(self.TONE, 0.5)
        self.pick()
        for step in range(1, 11):
            self.now += 1
            self.game_says(self.TONE, 0.5 + step * 0.004)
        self.assertEqual(self.found(), [self.TONE])

    def test_two_sends_and_their_late_echoes_are_not_changes(self):
        self.game_says(self.GLASSES, False)
        self.pick()
        self.core.hear("computer glasses on")
        self.core.hear("computer glasses off")
        self.game_says(self.GLASSES, True)
        self.game_says(self.GLASSES, False)
        self.now += 5
        self.game_says(self.GLASSES, False)
        self.assertEqual(self.found(), [])
        self.game_says(self.GLASSES, True)
        self.assertEqual(self.found(), [self.GLASSES])

    def test_background_movement_is_left_out_when_only_polling_sees_it(self):
        self.core.status["port"] = "Port 9001 is used by another app, so updates may lag."
        for value in (0.1, 0.3, 0.6):
            self.game_says(self.TONE, value)
            self.now += 3
        self.pick()
        self.game_says(self.TONE, 0.9)
        self.assertEqual(self.found(), [])

    def test_a_list_from_before_a_re_upload_is_not_used(self):
        self.assertEqual(self.core.start_picking(AVATAR, [self.GLASSES]), "")
        self.core.stop_picking()
        self.assertIn("re-uploaded", self.core.start_picking(AVATAR, ["/avatar/parameters/VF1_Gone"]))
        self.assertIsNone(self.found())

    def test_stops_when_told_or_when_the_avatar_reloads(self):
        self.pick()
        self.core.stop_picking()
        self.assertIsNone(self.found())
        self.pick()
        self.core.switch(AVATAR, fresh=True)
        self.assertIsNone(self.found())

    def test_the_window_can_ask(self):
        api = app.Api(self.core)
        self.assertEqual(api.pick_start(AVATAR), "")
        self.game_says(self.GLASSES, True)
        self.assertEqual(api.pick_read(AVATAR), [self.GLASSES])
        api.pick_stop()
        self.assertIsNone(api.pick_read(AVATAR))


class Extras(unittest.TestCase):
    """One toggle that changes several things."""

    GLASSES = "Toggle/ACCESSORIES Menu/Glasses"
    HEELS = "Toggle/BOTTOM Menu/Heels"
    DRESS = "Toggle/TOP Menu/Dress"
    TONE = "Radial/MATS Menu/Muscle Tone"
    LATCHED = "VF_x_Toggle/TOP Menu/Dress/Latched"

    def setUp(self):
        self.folder = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.folder)
        self.core = fake_core(self.folder)
        self.api = app.Api(self.core)

    @staticmethod
    def address(param):
        return "/avatar/parameters/" + param.replace(" ", "_")

    def rows(self):
        return self.api.editor(AVATAR)["controls"]

    def row(self, param):
        return next(c for c in self.rows() if c["param"] == param)

    def give(self, param, extra, **more):
        rows = self.rows()
        next(c for c in rows if c["param"] == param).update(extra=extra, **more)
        self.assertTrue(self.core.save_setup(AVATAR, rows))

    def sent(self):
        out = {a: v for a, v, _ in self.core.sender.sent}
        self.core.sender.sent.clear()
        return out

    def say(self, words):
        self.core.hear("computer " + words)
        return self.sent()

    def test_saying_it_changes_everything_on_it(self):
        self.give(self.GLASSES, [self.HEELS])
        self.assertEqual(self.row(self.GLASSES)["extra"], [self.HEELS])
        self.assertEqual(self.say("glasses on"), {self.address(self.GLASSES): True, self.address(self.HEELS): True})
        self.assertEqual(self.say("glasses off"), {self.address(self.GLASSES): False, self.address(self.HEELS): False})

    def test_flipping_follows_the_toggle_itself(self):
        self.give(self.GLASSES, [self.HEELS])
        self.core.on_message(self.address(self.GLASSES), True)
        self.core.on_message(self.address(self.HEELS), False)
        self.assertEqual(self.say("glasses"), {self.address(self.GLASSES): False, self.address(self.HEELS): False})

    def test_undo_puts_each_back_as_it_was(self):
        self.give(self.GLASSES, [self.HEELS])
        self.core.on_message(self.address(self.GLASSES), False)
        self.core.on_message(self.address(self.HEELS), True)
        self.say("glasses on")
        self.assertEqual(self.say("undo"), {self.address(self.GLASSES): False})
        self.say("glasses off")  # only the heels differ by now
        self.assertEqual(self.say("undo"), {self.address(self.HEELS): True})

    def test_a_preset_takes_the_extras_and_its_own_choice_wins(self):
        self.give(self.GLASSES, [self.HEELS, self.DRESS])
        self.core.apply_steps("x", [{"param": self.GLASSES, "value": True}, {"param": self.HEELS, "value": False}])
        self.assertEqual(self.sent(), {self.address(self.GLASSES): True, self.address(self.HEELS): False,
                                       self.address(self.DRESS): True})

    def test_another_type_is_not_changed_and_a_missing_one_is_kept(self):
        self.give(self.GLASSES, [self.TONE, "Gone/Thing", self.GLASSES])
        row = self.row(self.GLASSES)
        self.assertEqual(row["extra"], [self.TONE, "Gone/Thing"])
        self.assertEqual(row["more"], [])
        self.assertEqual(self.say("glasses on"), {self.address(self.GLASSES): True})
        self.give(self.GLASSES, row["extra"])
        self.assertEqual(self.row(self.GLASSES)["extra"], [self.TONE, "Gone/Thing"])

    def test_the_test_button_tries_them_together_and_puts_them_back(self):
        self.give(self.GLASSES, [self.HEELS])
        self.assertEqual(self.core.test_param(AVATAR, self.GLASSES, [self.HEELS]), "Sent")
        self.assertEqual(self.sent(), {self.address(self.GLASSES): True, self.address(self.HEELS): True})
        self.core.test_param(AVATAR, self.GLASSES, [self.HEELS])
        self.assertEqual(self.sent(), {self.address(self.GLASSES): False, self.address(self.HEELS): False})

    def test_an_opposite_named_extra_gets_the_opposite_value(self):
        control = {"param": "A", "name": "A", "type": "Bool", "extra": ["B Disabled"]}
        avatar = {"params": [{"param": p, "address": "/avatar/parameters/" + p, "type": "Bool"}
                             for p in ("A", "B Disabled")]}
        core_module.Core.find_extras(avatar, [control], {"B Disabled": {"name": "B", "inverted": True}})
        self.assertTrue(control["more"][0]["inverted"])

    def test_for_all_avatars_the_extras_go_along(self):
        self.give(self.GLASSES, [self.HEELS], shared=True)
        other = "avtr_00000000-0000-0000-0000-000000000002"
        path = os.path.join(self.folder, other + ".json")
        with open(path, "w") as handle:
            json.dump({"id": other, "name": "Other", "parameters": [
                {"name": p, "input": {"address": self.address(p), "type": "Bool"}}
                for p in (self.GLASSES, self.HEELS)]}, handle)
        self.core.files[other] = path
        row = next(c for c in self.api.editor(other)["controls"] if c["param"] == self.GLASSES)
        self.assertEqual([e["param"] for e in row["more"]], [self.HEELS])

    def test_a_re_upload_moves_the_extras(self):
        path = self.core.files[AVATAR]
        self.give(self.GLASSES, [self.HEELS])

        def tag(old, new):
            with open(path) as handle:
                data = json.load(handle)
            for item in data["parameters"]:
                if item["name"] == old:
                    item["name"] = new
            with open(path, "w") as handle:
                json.dump(data, handle)

        tag(self.HEELS, "VF7_" + self.HEELS)
        self.assertEqual(self.row(self.GLASSES)["extra"], ["VF7_" + self.HEELS])

    def test_an_extra_the_list_would_hide_is_still_offered(self):
        self.give(self.GLASSES, [self.LATCHED])
        self.assertIn(self.LATCHED, [p["param"] for p in self.api.editor(AVATAR)["params"]])

    def test_older_saves_have_none(self):
        self.assertEqual({tuple(c["extra"]) for c in self.rows()}, {()})


class Order(unittest.TestCase):
    """Toggles and presets dragged into another order."""

    GLASSES, HEELS, DRESS, TONE = Extras.GLASSES, Extras.HEELS, Extras.DRESS, Extras.TONE
    OTHER = "avtr_00000000-0000-0000-0000-000000000002"

    def setUp(self):
        self.folder = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.folder)
        self.core = fake_core(self.folder)
        self.api = app.Api(self.core)

    def another(self, params):
        path = os.path.join(self.folder, self.OTHER + ".json")
        with open(path, "w") as handle:
            json.dump({"id": self.OTHER, "name": "Other", "parameters": [
                {"name": p, "input": {"address": Extras.address(p), "type": "Float" if p == self.TONE else "Bool"}}
                for p in params]}, handle)
        self.core.files[self.OTHER] = path

    def save(self, rows=None, presets=None, avatar=AVATAR):
        acts = {"dragged": rows is not None, "presets_dragged": presets is not None}
        opened = self.api.editor(avatar)
        rows = opened["controls"] if rows is None else rows(opened["controls"])
        presets = opened["presets"] if presets is None else presets(opened["presets"])
        self.assertTrue(self.core.save_setup(avatar, rows, presets, {**self.did, **acts}))

    did = {}

    def toggles(self, avatar=AVATAR):
        return [c["name"] for c in self.api.editor(avatar)["controls"]]

    def presets(self, avatar=AVATAR):
        return [p["name"] for p in self.api.editor(avatar)["presets"]]

    def record(self):
        with open(self.core.setup_path(AVATAR)) as handle:
            return json.load(handle)

    def preset(self, name, everywhere=False):
        return {"name": name, "also": [], "global": everywhere, "steps": [{"param": self.GLASSES, "value": True}]}

    def test_saving_without_dragging_keeps_no_order(self):
        self.save()
        self.assertNotIn("order", self.record())
        self.assertNotIn("slots", self.record())

    def test_a_dragged_toggle_stays_put(self):
        self.save(lambda rows: rows[::-1])
        wanted = ["Muscle Tone", "Dress", "Mini Dress", "Heels", "Glasses"]
        self.assertEqual(self.toggles(), wanted)
        self.assertEqual([c["name"] for c in self.core.controls], wanted)  # Now wearing
        self.save()  # an ordinary save afterwards
        self.assertEqual(self.toggles(), wanted)

    def test_a_new_toggle_goes_after_the_dragged_ones(self):
        self.save(lambda rows: rows[::-1])
        path = self.core.files[AVATAR]
        with open(path) as handle:
            data = json.load(handle)
        data["parameters"].insert(0, {"name": "Toggle/TOP Menu/Hat", "input": {"address": Extras.address("Toggle/TOP Menu/Hat"), "type": "Bool"}})
        with open(path, "w") as handle:
            json.dump(data, handle)
        self.assertEqual(self.toggles()[-1], "Hat")

    def test_a_shared_control_made_elsewhere_can_be_moved(self):
        extra = Extras.LATCHED  # something that isn't a toggle by itself
        self.another([self.GLASSES, extra])
        self.save(lambda rows: rows + [{"param": extra, "name": "thing", "also": [], "menu": "Added",
                                        "use": True, "custom": True, "shared": True, "type": "Bool"}],
                  avatar=self.OTHER)
        self.assertEqual(self.toggles()[-1], "thing")
        self.save(lambda rows: rows[-1:] + rows[:-1])
        self.assertEqual(self.toggles()[0], "thing")

    def test_a_re_upload_keeps_the_order(self):
        self.save(lambda rows: rows[::-1])
        path = self.core.files[AVATAR]
        with open(path) as handle:
            data = json.load(handle)
        for item in data["parameters"]:
            if item["name"] == self.HEELS:
                item["name"] = "VF7_" + self.HEELS
        with open(path, "w") as handle:
            json.dump(data, handle)
        self.assertEqual(self.toggles(), ["Muscle Tone", "Dress", "Mini Dress", "Heels", "Glasses"])

    def test_an_order_never_changes_what_a_shared_setting_lands_on(self):
        self.another([self.HEELS, self.DRESS, self.GLASSES])
        rows = self.api.editor(AVATAR)["controls"]
        next(c for c in rows if c["param"] == self.GLASSES).update(shared=True, name="specs")
        self.assertTrue(self.core.save_setup(AVATAR, rows))
        before = {c["param"]: c["name"] for c in self.api.editor(self.OTHER)["controls"]}
        self.save(lambda rows: rows[::-1], avatar=self.OTHER)
        self.assertEqual({c["param"]: c["name"] for c in self.api.editor(self.OTHER)["controls"]}, before)

    def test_presets_keep_their_order_mixed_with_global_ones(self):
        self.save(presets=lambda p: [self.preset("one"), self.preset("all", True), self.preset("two")])
        self.assertEqual(self.presets(), ["one", "all", "two"])
        self.assertEqual([p["name"] for p in self.core.presets], ["one", "all", "two"])
        self.save(presets=lambda p: p[::-1])
        self.assertEqual(self.presets(), ["two", "all", "one"])
        self.save(presets=lambda p: sorted(p, key=lambda x: not x.get("global")))
        self.assertEqual(self.presets(), ["all", "two", "one"])

    def test_global_presets_have_one_order_everywhere(self):
        self.another([self.GLASSES])
        self.save(presets=lambda p: [self.preset("a", True), self.preset("b", True)])
        self.save(presets=lambda p: [self.preset("mine")] + p, avatar=self.OTHER)
        self.save(presets=lambda p: [p[1], p[0]])
        self.assertEqual(self.presets(), ["b", "a"])
        self.assertEqual(self.presets(self.OTHER), ["mine", "b", "a"])

    def test_a_preset_that_is_dropped_does_not_shift_the_others(self):
        empty = {"name": "nothing", "also": [], "global": True, "steps": []}
        self.save(presets=lambda p: [empty, self.preset("mine"), self.preset("all", True)])
        self.assertEqual(self.presets(), ["mine", "all"])
        self.assertNotIn("slots", self.record())

    def test_saving_toggles_alone_keeps_the_preset_order(self):
        self.save(presets=lambda p: [self.preset("all", True), self.preset("mine")])
        self.assertTrue(self.core.save_setup(AVATAR, self.api.editor(AVATAR)["controls"]))
        self.assertEqual(self.presets(), ["all", "mine"])


class DeletingEverywhere(unittest.TestCase):
    """Something ticked "All avatars" has to go from all of them."""

    OTHER = Order.OTHER

    def setUp(self):
        self.folder = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.folder)
        self.core = fake_core(self.folder)
        self.api = app.Api(self.core)
        path = os.path.join(self.folder, self.OTHER + ".json")
        with open(path, "w") as handle:
            json.dump({"id": self.OTHER, "name": "Other", "parameters": [
                {"name": p, "input": {"address": Extras.address(p), "type": "Bool"}}
                for p in (Extras.GLASSES, Extras.LATCHED)]}, handle)
        self.core.files[self.OTHER] = path

    def add(self, avatar, **more):
        rows = self.api.editor(avatar)["controls"]
        rows = [c for c in rows if c["param"] != Extras.LATCHED]
        rows.append({"param": Extras.LATCHED, "name": "thing", "also": [], "menu": "Added",
                     "use": True, "custom": True, **more})
        self.assertTrue(self.core.save_setup(avatar, rows))

    def listed(self, avatar):
        return [c["name"] for c in self.api.editor(avatar)["controls"] if c["param"] == Extras.LATCHED]

    def test_a_copy_added_separately_goes_too(self):
        self.add(self.OTHER)
        self.add(AVATAR, shared=True)
        rows = [c for c in self.api.editor(AVATAR)["controls"] if c["param"] != Extras.LATCHED]
        self.assertTrue(self.core.save_setup(AVATAR, rows, acts={"deleted": [Extras.LATCHED]}))
        self.assertEqual((self.listed(AVATAR), self.listed(self.OTHER)), ([], []))

    def test_pointing_it_elsewhere_leaves_the_separate_copy(self):
        self.add(self.OTHER)
        self.add(AVATAR, shared=True)
        rows = self.api.editor(AVATAR)["controls"]
        row = next(c for c in rows if c["param"] == Extras.LATCHED)
        del row["source"]
        row.update(param="VF_x_Toggle/TOP Menu/Dress/Spare")
        path = self.core.files[AVATAR]
        with open(path) as handle:
            data = json.load(handle)
        data["parameters"].append({"name": row["param"], "input": {"address": "/avatar/parameters/x", "type": "Bool"}})
        with open(path, "w") as handle:
            json.dump(data, handle)
        self.assertTrue(self.core.save_setup(AVATAR, rows))
        self.assertEqual(self.listed(self.OTHER), ["thing"])


class SmallAvatars(unittest.TestCase):
    """Helpers: made-up avatars with exactly the parameters a test needs."""

    def setUp(self):
        self.folder = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.folder)
        self.core = fake_core(self.folder)
        self.api = app.Api(self.core)

    address = staticmethod(Extras.address)

    def write(self, avatar, *params):
        """params are names, or (name, type)."""
        params = [p if isinstance(p, tuple) else (p, "Bool") for p in params]
        path = os.path.join(self.folder, avatar + ".json")
        with open(path, "w") as handle:
            json.dump({"id": avatar, "name": avatar[-2:], "parameters": [
                {"name": p, "input": {"address": self.address(p), "type": t}} for p, t in params]}, handle)
        self.core.files[avatar] = path

    def give(self, avatar, param, **change):
        rows = self.api.editor(avatar)["controls"]
        next(c for c in rows if c["param"] == param).update(change)
        self.assertTrue(self.core.save_setup(avatar, rows))

    def row(self, avatar, param):
        return next(c for c in self.api.editor(avatar)["controls"] if c["param"] == param)

    A = "avtr_00000000-0000-0000-0000-0000000000aa"
    B = "avtr_00000000-0000-0000-0000-0000000000bb"


class ReviewOf26(SmallAvatars):
    """What the review of 2.6.0 turned up."""

    def test_saving_elsewhere_keeps_a_shared_extra_as_it_was(self):
        self.write(self.A, "Toggle/Hat", "VF1_Toggle/Glow")
        self.write(self.B, "Toggle/Hat", "VF2_Toggle/Glow")
        self.give(self.A, "Toggle/Hat", extra=["VF1_Toggle/Glow"], shared=True)
        self.give(self.B, "Toggle/Hat", also=["cap"])
        self.assertEqual(self.row(self.A, "Toggle/Hat")["extra"], ["VF1_Toggle/Glow"])
        self.assertEqual([e["param"] for e in self.row(self.B, "Toggle/Hat")["more"]], ["VF2_Toggle/Glow"])

    def test_an_order_does_not_change_what_counts_as_renamed(self):
        for dragged in (False, True):
            self.write(self.A, "VF1_Toggle/Glow", "VF2_Toggle/Glow")
            os.makedirs(os.path.dirname(self.core.setup_path(self.A)), exist_ok=True)
            with open(self.core.setup_path(self.A), "w") as handle:
                saved = {"param": "VF1_Toggle/Glow", "name": "glow", "custom": False}
                json.dump({"controls": [saved], **({"order": ["VF2_Toggle/Glow", "VF1_Toggle/Glow"]}
                                                   if dragged else {})}, handle)
            self.write(self.A, "VF3_Toggle/Glow", "VF2_Toggle/Glow")
            self.core.load_avatar(self.A)
            with open(self.core.setup_path(self.A)) as handle:
                self.assertEqual(json.load(handle)["controls"][0]["param"], "VF1_Toggle/Glow")

    def test_an_extra_is_as_inverted_as_its_own_toggle(self):
        self.write(self.A, "Toggle/Hat", "Toggle/GlowDisabled")
        self.give(self.A, "Toggle/GlowDisabled", name="glow disabled")
        self.give(self.A, "Toggle/Hat", extra=["Toggle/GlowDisabled"])
        self.core.switch(self.A)
        self.core.hear("computer hat on")
        self.assertEqual({a: v for a, v, _ in self.core.sender.sent},
                         {self.address("Toggle/Hat"): True, self.address("Toggle/GlowDisabled"): True})

    def test_test_twice_puts_each_back(self):
        hat, heels = Extras.GLASSES, Extras.HEELS
        self.core.on_message(self.address(hat), False)
        self.core.on_message(self.address(heels), True)
        self.core.test_param(AVATAR, hat, [heels])
        self.core.sender.sent.clear()
        self.core.test_param(AVATAR, hat, [heels])
        self.assertEqual({a: v for a, v, _ in self.core.sender.sent},
                         {self.address(hat): False, self.address(heels): True})

    def test_try_follows_what_is_on_screen(self):
        self.give(AVATAR, Extras.GLASSES, extra=[Extras.HEELS])
        step = [{"param": Extras.GLASSES, "value": True}]
        self.api.apply_preset(AVATAR, "x", step, {Extras.GLASSES: [Extras.DRESS]})
        self.assertEqual({a for a, _, _ in self.core.sender.sent},
                         {self.address(Extras.GLASSES), self.address(Extras.DRESS)})
        self.assertEqual(self.row(AVATAR, Extras.GLASSES)["extra"], [Extras.HEELS])

    def test_dragging_a_control_just_added_is_kept(self):
        rows = self.api.editor(AVATAR)["controls"]
        new = {"param": Extras.LATCHED, "name": "new", "custom": True, "menu": "Added"}
        self.assertTrue(self.core.save_setup(AVATAR, [new] + rows, None, {"dragged": True}))
        self.assertEqual(self.api.editor(AVATAR)["controls"][0]["name"], "new")

    def test_a_missing_toggle_keeps_its_place(self):
        self.write(self.A, "Toggle/Socks", "Toggle/Coat", "Toggle/Hat")
        rows = self.api.editor(self.A)["controls"]
        self.core.save_setup(self.A, rows, None, {"dragged": True})
        self.write(self.A, "Toggle/Socks", "Toggle/Hat")
        self.core.save_setup(self.A, self.api.editor(self.A)["controls"])
        self.write(self.A, "Toggle/Socks", "Toggle/Coat", "Toggle/Hat")
        self.assertEqual([c["name"] for c in self.api.editor(self.A)["controls"]], ["Socks", "Coat", "Hat"])

    def test_many_extras_are_all_kept(self):
        extras = [f"Toggle/Bit{n}" for n in range(45)]
        self.write(self.A, "Toggle/Hat", *extras)
        self.give(self.A, "Toggle/Hat", extra=extras)
        self.assertEqual(len(self.row(self.A, "Toggle/Hat")["more"]), 45)

    def test_adding_a_preset_without_dragging_stores_no_order(self):
        preset = lambda name, everywhere: {"name": name, "also": [], "global": everywhere,
                                           "steps": [{"param": Extras.GLASSES, "value": True}]}
        rows = self.api.editor(AVATAR)["controls"]
        self.core.save_setup(AVATAR, rows, [preset("all", True), preset("mine", False)])
        self.assertEqual([p["name"] for p in self.api.editor(AVATAR)["presets"]], ["mine", "all"])


class SecondReview(SmallAvatars):
    """What the re-check turned up."""

    def add(self, avatar, param, name, **more):
        rows = [c for c in self.api.editor(avatar)["controls"] if c["param"] != param]
        rows.append({"param": param, "name": name, "also": [], "menu": "Added",
                     "use": True, "custom": True, **more})
        self.assertTrue(self.core.save_setup(avatar, rows))

    def remove(self, avatar, param, *rows_after):
        rows = [c for c in self.api.editor(avatar)["controls"] if c["param"] != param]
        self.assertTrue(self.core.save_setup(avatar, rows + list(rows_after), None, {"deleted": [param]}))

    def names_on(self, avatar, param):
        return [c["name"] for c in self.api.editor(avatar)["controls"] if c["param"] == param]

    def test_deleting_spares_a_different_control_on_the_same_parameter(self):
        for name, kind in (("other", "Bool"), ("glow", "Int")):
            self.write(self.A, ("My/Latched", "Bool"))
            self.write(self.B, ("My/Latched", kind))
            self.add(self.B, "My/Latched", name)
            self.add(self.A, "My/Latched", "glow", shared=True)
            self.remove(self.A, "My/Latched")
            self.assertEqual(self.names_on(self.B, "My/Latched"), [name])

    def test_a_row_shared_only_since_the_page_opened_is_not_deleted_with_it(self):
        self.write(self.A, "Toggle/Hat", "My/Thing/Latched")
        self.add(self.A, "My/Thing/Latched", "shine")
        rows = self.api.editor(self.A)["controls"]
        entry = {"param": "Gone/Glow_IsPosed", "name": "shine", "type": "Bool", "custom": True}
        with open(self.core.global_controls_path(), "w") as handle:
            json.dump([entry], handle)
        self.core.save_setup(self.A, [c for c in rows if c["param"] != "My/Thing/Latched"])
        self.assertEqual([e["name"] for e in self.core.global_controls()], ["shine"])

    def test_a_shared_extra_that_is_this_avatars_main_one_is_kept(self):
        one, two = "VF1_My/Latched", "VF2_My/Latched"
        self.write(self.A, one, two)
        self.write(self.B, two)
        self.add(self.A, one, "glow", shared=True, extra=[two])
        self.give(self.B, two, also=["shine"])
        self.assertEqual(self.row(self.A, one)["extra"], [two])

    def test_deleted_then_added_again_does_not_bring_the_shared_one_back(self):
        self.write(self.A, "My/Latched")
        self.write(self.B, "My/Latched")
        self.add(self.A, "My/Latched", "glow", shared=True)
        self.remove(self.A, "My/Latched", {"param": "My/Latched", "name": "mine", "custom": True, "menu": "Added"})
        self.assertEqual((self.names_on(self.A, "My/Latched"), self.names_on(self.B, "My/Latched")), (["mine"], []))

    def test_test_follows_a_renamed_opposite_toggle(self):
        self.write(self.A, "Toggle/Hat", "Toggle/GlowDisabled")
        self.give(self.A, "Toggle/GlowDisabled", name="glow disabled")
        self.core.switch(self.A)
        self.core.test_param(self.A, "Toggle/Hat", ["Toggle/GlowDisabled"])
        self.assertEqual({v for _, v, _ in self.core.sender.sent}, {True})

    def test_two_tests_sharing_something_keep_their_own_way_back(self):
        hat, heels, dress = Extras.GLASSES, Extras.HEELS, Extras.DRESS
        for param in (hat, heels, dress):
            self.core.on_message(self.address(param), False)
        self.core.test_param(AVATAR, hat, [dress])
        self.core.test_param(AVATAR, heels, [dress])
        self.core.sender.sent.clear()
        self.core.test_param(AVATAR, hat, [])  # the extra was taken off in between
        self.assertEqual({a: v for a, v, _ in self.core.sender.sent},
                         {self.address(hat): False, self.address(dress): False})

    def test_an_extra_says_which_saved_name_it_is(self):
        self.write(self.A, "Toggle/Hat", "VF1_Toggle/Glow")
        self.write(self.B, "Toggle/Hat", "VF2_Toggle/Glow")
        self.give(self.A, "Toggle/Hat", extra=["VF1_Toggle/Glow"], shared=True)
        self.assertEqual([(e["saved"], e["param"]) for e in self.row(self.B, "Toggle/Hat")["more"]],
                         [("VF1_Toggle/Glow", "VF2_Toggle/Glow")])


class WhatsNew(unittest.TestCase):
    def test_this_version_is_listed_in_the_app(self):
        with open(os.path.join(app.ROOT, "ui", "guide.js"), encoding="utf-8") as handle:
            self.assertIn(f'["{app.VERSION}", [', handle.read())


class Naming(unittest.TestCase):
    """Toggle names: filler words, shared names, menu renames and re-uploads."""
    A = "avtr_00000000-0000-0000-0000-00000000000a"
    B = "avtr_00000000-0000-0000-0000-00000000000b"
    SET = ["VF100_XY Rainbow/Toggle", "VF100_Notebook/Toggle", "VF100_XY Rainbow/PhysBones",
           "VF100_Tail/PhysBones", "VF100_LC/LeftArm/Toggle"]

    def setUp(self):
        self.folder = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.folder)
        self.data = os.path.join(self.folder, "data")
        self.files = {}
        self.core = core_module.Core(self.data, FakeSender())
        self.avatar(self.A, self.SET)

    def avatar(self, avatar_id, params):
        path = self.files[avatar_id] = os.path.join(self.folder, avatar_id + ".json")
        with open(path, "w") as handle:
            json.dump({"name": "Test", "parameters": [
                {"name": p, "input": {"address": "/avatar/parameters/" + p.replace(" ", "_"), "type": t}}
                for p, t in (q if isinstance(q, tuple) else (q, "Bool") for q in params)]}, handle)
        self.core.files = self.files

    def rows(self, avatar_id=None):
        return self.core.build_controls(self.core.load_avatar(avatar_id or self.A))

    def named(self, avatar_id=None):
        return {c["param"].split("_", 1)[1]: c["name"] for c in self.rows(avatar_id)}

    @staticmethod
    def pick(rows, ending):
        return next(c for c in rows if c["param"].endswith(ending))

    def old_save(self, names_by_param):
        """A setup file as version 2.1 wrote it."""
        core_module._save(self.core.setup_path(self.A), {"controls": [
            {"param": p, "name": n, "also": [], "menu": "x", "use": True, "custom": False,
             "removed": False, "chosen": True} for p, n in names_by_param.items()], "presets": [
            {"name": "snack", "also": [], "steps": [{"param": self.SET[0], "value": True}]}]})

    def test_filler_and_shared_names_use_the_menu(self):
        self.assertEqual(self.named(), {
            "XY Rainbow/Toggle": "Xy Rainbow", "Notebook/Toggle": "Notebook",
            "XY Rainbow/PhysBones": "Xy Rainbow Phys Bones", "Tail/PhysBones": "Tail Phys Bones",
            "LC/LeftArm/Toggle": "Left Arm"})

    def test_a_menus_name_never_stands_in_for_off_or_disable(self):
        found = discover.toggles([{"param": p, "type": "Bool"} for p in ["Hats/Off", "Hats/Enable"]])
        self.assertEqual([c["name"] for c in found], ["Off", "Hats"])

    def test_a_divider_cannot_take_a_menu_toggles_name(self):
        found = discover.toggles([{"param": p, "type": "Bool"} for p in
                                  ["Katana/Toggle", "------- Katana -------"]])
        self.assertEqual(sorted(c["name"] for c in found), ["Katana", "Katana 2"])

    def test_a_rename_follows_only_its_own_toggle(self):
        rows = self.rows()
        self.pick(rows, "Notebook/Toggle")["name"] = "Board"
        self.core.save_setup(self.A, rows)
        self.avatar(self.B, ["VF7_Notebook/Toggle", "VF7_XY Rainbow/Toggle", "VF7_Desk/Toggle"])
        self.assertEqual(self.named(self.B), {"Notebook/Toggle": "Board",
                                              "XY Rainbow/Toggle": "Xy Rainbow", "Desk/Toggle": "Desk"})

    def test_a_rename_is_not_carried_between_look_alikes(self):
        self.avatar(self.B, ["VF_aaaaaaaa_Pocket", "VF_bbbbbbbb_Pocket"])
        rows = self.rows(self.B)
        rows[0]["name"] = "Mouth"
        self.core.save_setup(self.B, rows)
        self.assertEqual([c["name"] for c in self.rows(self.B)], ["Mouth", "Pocket 2"])
        self.assertEqual(self.core.labels, {})

    def test_old_saves_get_the_new_names_but_keep_what_you_typed(self):
        self.old_save({self.SET[0]: "Toggle", self.SET[1]: "My Board", self.SET[2]: "Phys Bones"})
        found = self.named()
        self.assertEqual((found["XY Rainbow/Toggle"], found["Notebook/Toggle"], found["XY Rainbow/PhysBones"]),
                         ("Xy Rainbow", "My Board", "Xy Rainbow Phys Bones"))

    def test_a_name_you_type_stays_even_if_it_was_the_old_one(self):
        rows = self.rows()
        self.pick(rows, "Rainbow/Toggle")["name"] = "Toggle"
        self.core.save_setup(self.A, rows)
        self.assertEqual(self.named()["XY Rainbow/Toggle"], "Toggle")

    def test_renaming_a_menu_renames_everything_under_it(self):
        rows = self.rows()
        self.pick(rows, "Notebook/Toggle")["name"] = "Board"
        self.core.save_setup(self.A, rows)  # saved names still follow, unless typed
        self.core.switch(self.A)
        self.assertEqual(self.core.rename_menu(["Xy Rainbow"], " Yellow  Rainbow ")["name"], "Yellow Rainbow")
        self.core.rename_menu(["Notebook"], "Office")
        found = {c["param"].split("_", 1)[1]: (c["menu"], c["name"]) for c in self.core.controls}
        self.assertEqual(found["XY Rainbow/Toggle"], ("Yellow Rainbow", "Yellow Rainbow"))
        self.assertEqual(found["XY Rainbow/PhysBones"], ("Yellow Rainbow", "Yellow Rainbow Phys Bones"))
        self.assertEqual(found["Notebook/Toggle"], ("Office", "Board"))
        self.core.settings["listening"] = True
        self.assertTrue(self.core.hear("computer yellow rainbow on"))
        again = core_module.Core(self.data, FakeSender())  # remembered
        self.assertEqual(again.menus["Xy Rainbow"], "Yellow Rainbow")
        self.assertEqual(self.core.rename_menu(["Xy Rainbow"], "")["name"], "Xy Rainbow")
        self.assertEqual(self.named()["XY Rainbow/Toggle"], "Xy Rainbow")

    def test_new_tags_keep_your_names_and_presets(self):
        rows = self.rows()
        self.pick(rows, "Rainbow/Toggle").update(name="Sweet", also=["treat"])
        self.core.save_setup(self.A, rows, [{"name": "snack", "also": [],
                                             "steps": [{"param": self.SET[0], "value": True}]}])
        self.core.labels = {}
        self.avatar(self.A, [p.replace("VF100_", "VF_Ab3dEf9h_") for p in self.SET])
        row = self.pick(self.rows(), "Rainbow/Toggle")
        self.assertEqual((row["param"], row["name"], row["also"]),
                         ("VF_Ab3dEf9h_XY Rainbow/Toggle", "Sweet", ["treat"]))
        self.assertEqual(self.core.own_presets(self.A)[0]["steps"][0]["param"], row["param"])
        self.assertTrue(os.path.exists(self.core.setup_path(self.A) + ".before-retag"))

    def test_an_unclear_new_tag_moves_nothing(self):
        self.old_save({self.SET[0]: "Sweet"})
        self.avatar(self.A, ["VF1_XY Rainbow/Toggle2", "VF_aaaaaaaa_Pocket", "VF_bbbbbbbb_Pocket"])
        self.assertEqual(core_module.retagged(["VF1_Pocket"], ["VF_aaaaaaaa_Pocket", "VF_bbbbbbbb_Pocket"]), {})
        self.rows()
        self.assertEqual(self.core.saved_controls(self.A)[0]["param"], self.SET[0])

    def test_a_global_preset_finds_the_toggle_under_another_tag(self):
        step = [{"param": "VF100_XY Rainbow/Toggle", "value": True, "name": "Old words"}]
        self.avatar(self.B, ["VF9_XY Rainbow/Toggle", "VF9_Desk/Toggle"])
        found, missing = core_module.match_steps(step, self.rows(self.B))
        self.assertEqual(([c["param"] for c, _ in found], missing), (["VF9_XY Rainbow/Toggle"], []))


    def added(self, avatar_id, param, name, **more):
        rows = self.rows(avatar_id)
        rows.append({"param": param, "name": name, "also": [], "custom": True, **more})
        self.core.save_setup(avatar_id, rows)

    def test_saving_an_out_of_date_page_after_a_reupload_loses_nothing(self):
        self.avatar(self.A, ["Toggle/HAT Menu/Cap", "VF1_Board/Toggle", ("VF1_Glow", "Float")])
        self.added(self.A, "VF1_Glow", "Shine", shared=True)
        preset = {"name": "work", "also": [], "steps": [{"param": "VF1_Board/Toggle", "value": True}]}
        self.core.save_setup(self.A, self.rows(), [preset])
        open_page, open_presets = self.rows(), self.core.editor_presets(self.A, self.rows())
        self.avatar(self.A, ["Toggle/HAT Menu/Cap", "VF2_Board/Toggle", ("VF2_Glow", "Float")])
        self.core.save_setup(self.A, open_page, open_presets)
        self.assertEqual([e["name"] for e in self.core.global_controls()], ["Shine"])
        self.assertEqual(self.core.own_presets(self.A)[0]["steps"][0]["param"], "VF2_Board/Toggle")
        self.assertIn("Shine", [c["name"] for c in self.rows()])

    def test_filler_words_never_match_another_toggle_by_name(self):
        self.avatar(self.A, ["VF1_Board/Toggle"])
        rows = self.rows()
        rows[0].update(also=["slate"], shared=True)
        self.core.save_setup(self.A, rows, [{"name": "work", "also": [], "global": True,
                                             "steps": [{"param": "VF1_Board/Toggle", "value": True}]}])
        self.avatar(self.B, ["VF9_Desk/Toggle"])
        rows = self.rows(self.B)
        self.assertEqual((rows[0]["also"], rows[0].get("shared")), ([], None))
        self.assertEqual(self.core.load_presets(self.B, rows), [])

    def test_two_possible_new_places_means_neither(self):
        for current in (["VF2_Pocket", "VF3_Pocket"], ["VF3_Pocket", "VF2_Pocket"]):
            self.assertEqual(core_module.retagged(["VF1_Pocket"], current), {})
        self.assertEqual(core_module.retagged(["VF1_Hat"], ["VF9_VF2_Hat", "VF2_Hat"]), {"VF1_Hat": "VF2_Hat"})

    def test_saving_something_else_leaves_a_shared_name_alone(self):
        self.avatar(self.A, ["VF1_Board/Toggle"])
        self.avatar(self.B, ["VF2_Board/Toggle"])
        rows = self.rows()
        rows[0]["name"] = "Slate"
        self.core.save_setup(self.A, rows)
        rows = self.rows(self.B)
        rows[0].update(name="Board", shared=True)
        self.core.labels = {}
        self.core.save_setup(self.B, rows)
        before = self.core.global_controls()
        self.core.save_setup(self.A, self.rows(), [{"name": "work", "also": [],
                                                    "steps": [{"param": "VF1_Board/Toggle", "value": True}]}])
        self.assertEqual(self.core.global_controls(), before)

    def test_old_renames_come_over_only_where_it_is_certain(self):
        def upgrade(saved):
            shutil.rmtree(self.data, True)
            core_module._save(os.path.join(self.data, "labels.json"), {"Toggle": "Slate"})
            core_module._save(os.path.join(self.data, "avatars", self.A + ".json"),
                              {"controls": [{"param": p, "name": "Slate"} for p in saved]})
            return core_module.Core(self.data, FakeSender()).labels
        self.assertEqual(upgrade(["VF1_Board/Toggle"]), {"Board/Toggle": "Slate"})
        self.assertEqual(upgrade(["VF1_Board/Toggle", "VF1_Desk/Toggle"]), {})

    def test_a_damaged_renames_file_does_not_stop_avatars_loading(self):
        core_module._save(os.path.join(self.data, "renames.json"), {"Notebook/Toggle": 123})
        self.core = core_module.Core(self.data, FakeSender())
        self.core.files = self.files
        self.assertEqual(self.named()["Notebook/Toggle"], "Notebook")

    def test_deleting_everywhere_still_finds_the_original_after_a_reupload(self):
        self.avatar(self.A, [("VF1_Glow", "Float")])
        self.avatar(self.B, [("VF5_Glow", "Float")])
        self.added(self.A, "VF1_Glow", "Shine", shared=True)
        self.avatar(self.A, [("VF2_Glow", "Float")])
        self.assertEqual([c["name"] for c in self.rows()], ["Shine"])
        self.core.save_setup(self.B, [c for c in self.rows(self.B) if c["name"] != "Shine"])
        self.assertEqual((self.core.global_controls(), self.rows()), ([], []))

    def test_an_added_control_finds_its_parameter_before_a_look_alike(self):
        self.avatar(self.A, [("VF1_Glow", "Float")])
        self.added(self.A, "VF1_Glow", "Shine", shared=True)
        self.avatar(self.B, [("VF2_Glow", "Float"), ("Radial/FUR Menu/Shine", "Float")])
        rows = {c["param"]: c for c in self.rows(self.B)}
        self.assertTrue(rows["VF2_Glow"].get("shared"))
        self.assertFalse(rows["Radial/FUR Menu/Shine"].get("shared"))

    def test_renaming_a_menu_back_leaves_a_look_alike_alone(self):
        self.core.rename_menu(["Coat"], "Jacket")
        self.core.rename_menu(["Coat"], "Coat")
        self.assertEqual(self.core.menus, {})

    def test_left_and_right_are_told_apart_by_the_menu_above(self):
        found = discover.toggles([{"param": p, "type": "Bool"} for p in
                                  ["VF1_Left/Arm/Toggle", "VF2_Right/Arm/Toggle"]])
        self.assertEqual([c["name"] for c in found], ["Left Arm", "Right Arm"])


    def open_page(self, avatar_id):
        """What the window holds after opening the Edit page."""
        rows = self.rows(avatar_id)
        self.core.opened(avatar_id, rows)
        return rows, self.core.editor_presets(avatar_id, core_module.active(rows))

    def test_saving_one_avatar_never_moves_another_avatars_global_step(self):
        glows = [("VF1_Glow", "Float"), ("VF2_Glow", "Float")]
        self.avatar(self.A, glows)
        self.avatar(self.B, [("VF2_Glow", "Float"), "Toggle/HAT Menu/Cap"])
        rows = self.rows()
        rows += [{"param": p, "name": n, "also": [], "custom": True}
                 for p, n in (("VF1_Glow", "Eye Glow"), ("VF2_Glow", "Tail Glow"))]
        self.core.save_setup(self.A, rows, [{"name": "night", "also": [], "global": True,
                                             "steps": [{"param": "VF1_Glow", "value": 1.0}]}])
        before = self.core.global_presets()
        self.core.save_setup(self.B, *self.open_page(self.B))
        self.assertEqual(self.core.global_presets(), before)

    def test_a_page_opened_before_a_control_arrived_cannot_delete_it(self):
        self.avatar(self.A, [("VF1_Glow", "Float")])
        self.avatar(self.B, ["Toggle/HAT Menu/Cap"])
        self.added(self.A, "VF1_Glow", "Shine", shared=True)
        rows, presets = self.open_page(self.B)
        self.avatar(self.B, ["Toggle/HAT Menu/Cap", ("VF5_Glow", "Float")])
        self.core.save_setup(self.B, rows, presets)
        self.assertEqual([e["name"] for e in self.core.global_controls()], ["Shine"])
        self.assertIn("Shine", [c["name"] for c in self.rows()])

    def test_left_is_never_taken_for_right(self):
        self.avatar(self.A, ["VF1_Left/PhysBones", "VF1_Right/PhysBones"])
        rows = self.rows()
        self.pick(rows, "Left/PhysBones").update(also=["left spring"], shared=True)
        self.core.save_setup(self.A, rows, [{"name": "bounce", "also": [], "global": True,
                                             "steps": [{"param": "VF1_Left/PhysBones", "value": True}]}])
        self.avatar(self.B, ["VF9_Right/PhysBones"])
        rows = self.rows(self.B)
        self.assertEqual((rows[0]["also"], self.core.load_presets(self.B, rows)), ([], []))

    def test_an_unclear_replacement_is_left_alone(self):
        self.avatar(self.A, ["VF1_Pocket", ("VF1_Glow", "Float")])
        rows = self.rows()
        rows[0].update(also=["slot"], shared=True)
        rows.append({"param": "VF1_Glow", "name": "Shine", "also": [], "custom": True, "shared": True})
        self.core.save_setup(self.A, rows, [{"name": "dock", "also": [], "global": True,
                                             "steps": [{"param": "VF1_Pocket", "value": True}]}])
        twins = ["VF_aaaaaaaa_Pocket", "VF_bbbbbbbb_Pocket"]
        for order in (twins, twins[::-1]):
            self.avatar(self.B, order + [("VF_aaaaaaaa_Glow", "Float"), ("VF_bbbbbbbb_Glow", "Float"),
                                         ("Radial/FUR Menu/Shine", "Float")])
            rows = self.rows(self.B)
            self.assertEqual([c["param"] for c in rows if c.get("shared")], [])
            self.assertEqual(self.core.load_presets(self.B, rows), [])

    def test_deleting_one_shared_control_keeps_its_twins_original(self):
        self.avatar(self.A, [("VF1_Glow", "Float"), ("VF2_Glow", "Float")])
        self.avatar(self.B, [("VF1_Glow", "Float"), ("VF2_Glow", "Float")])
        rows = self.rows()
        rows += [{"param": p, "name": n, "also": [], "custom": True, "shared": True}
                 for p, n in (("VF1_Glow", "One"), ("VF2_Glow", "Two"))]
        self.core.save_setup(self.A, rows)
        self.core.save_setup(self.B, [c for c in self.rows(self.B) if c["name"] != "One"])
        rows = self.rows(self.B)
        next(c for c in rows if c["name"] == "Two")["shared"] = False
        self.core.save_setup(self.B, rows)
        self.assertEqual([c["name"] for c in self.rows()], ["Two"])

    def test_an_out_of_date_page_does_not_invent_a_rename(self):
        self.avatar(self.A, ["VF1_Tail/PhysBones", "Toggle/HAT Menu/Cap"])
        rows, presets = self.open_page(self.A)
        self.avatar(self.A, ["VF1_Tail/PhysBones", "VF1_Ears/PhysBones", "Toggle/HAT Menu/Cap"])
        self.core.save_setup(self.A, rows, presets)
        self.assertEqual(self.core.labels, {})
        self.assertEqual(self.pick(self.rows(), "Tail/PhysBones")["name"], "Tail Phys Bones")

    def test_names_shared_by_the_last_version_stay_automatic(self):
        core_module._save(self.core.global_controls_path(), [
            {"param": "VF100_Notebook/Toggle", "name": "Toggle", "type": "Bool", "also": ["notes"],
             "use": True, "removed": False, "custom": False}])
        row = self.pick(self.rows(), "Notebook/Toggle")
        self.assertEqual((row["name"], row["also"]), ("Notebook", ["notes"]))

    def test_old_renames_of_grouped_toggles_come_over(self):
        self.avatar(self.A, ["APS_HideBody", "APS_AllowGrab", "APS_LockHandle"])
        self.addCleanup(setattr, vrchat, "avatar_files", vrchat.avatar_files)
        vrchat.avatar_files = lambda: self.files
        core_module._save(os.path.join(self.data, "labels.json"), {"HideBody": "Invisible"})
        core_module._save(self.core.setup_path(self.A),
                          {"controls": [{"param": "APS_HideBody", "name": "Invisible"}]})
        self.assertEqual(core_module.Core(self.data, FakeSender()).labels, {"APS_HideBody": "Invisible"})

    def test_typing_a_menus_own_name_never_merges_two_menus(self):
        self.core.rename_menu(["Coat"], "Jacket")
        self.core.rename_menu(["Coat", "Jacket"], "Coat")
        self.assertEqual(self.core.menus, {})


class Manners(unittest.TestCase):
    """Picture downloads: spaced out, backing off, never hammering. No real requests."""
    URL = "https://api.vrchat.cloud/api/1/image/file_x/1/256"

    def setUp(self):
        self.folder = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.folder, True)
        self.now = 1000.0
        self.asked = []
        self.answer = b"\x89PNG picture"
        for owner, name in ((vrchat, "pacer"), (vrchat.urllib.request, "build_opener")):
            self.addCleanup(setattr, owner, name, getattr(owner, name))
        vrchat.pacer = vrchat.Pacer(clock=lambda: self.now)
        vrchat.pacer.GAP = 0
        vrchat.urllib.request.build_opener = lambda *handlers: self

    def open(self, request, timeout):  # stands in for VRChat
        self.asked.append(request)
        if isinstance(self.answer, int):
            raise vrchat.urllib.error.HTTPError(request.full_url, self.answer, "", {"Retry-After": "30"}, None)
        return io.BytesIO(self.answer)

    def get(self, avatar="avtr_a", **more):
        return vrchat.thumbnail(avatar, self.URL, self.folder, **more)

    def test_downloaded_once_and_says_who_is_asking(self):
        self.assertTrue(self.get().startswith("data:image/png"))
        self.get()
        self.assertEqual(len(self.asked), 1)
        self.assertEqual(self.asked[0].get_header("User-agent"), vrchat.USER_AGENT)
        self.assertTrue(vrchat.USER_AGENT.startswith("V2OSC/"))

    def test_too_many_requests_stops_everything_for_longer_each_time(self):
        self.answer = 429
        with self.assertRaises(vrchat.urllib.error.HTTPError):
            self.get()
        for wait in (599, 601 + 1199):  # ten minutes, then twenty
            self.now += wait
            if wait == 599:
                with self.assertRaises(vrchat.Later):
                    self.get("avtr_b")
                self.assertEqual(len(self.asked), 1)
                self.now += 2
                with self.assertRaises(vrchat.urllib.error.HTTPError):
                    self.get("avtr_b")
            else:
                self.now = vrchat.pacer.quiet_until - 1
                with self.assertRaises(vrchat.Later):
                    self.get("avtr_c")
        self.assertEqual(len(self.asked), 2)
        self.assertEqual(vrchat.pacer.quiet_until - 1601.0, 1200)

    def test_a_deleted_picture_is_not_asked_for_again(self):
        self.answer = 404
        self.assertIsNone(self.get())
        self.assertIsNone(self.get())
        self.assertEqual(len(self.asked), 1)
        self.assertEqual(vrchat.pacer.quiet_until, 0)  # not a reason to stop the others

    def test_saying_no_or_closing_stops_the_queue(self):
        self.assertIsNone(self.get(allowed=lambda: False))
        vrchat.pacer.closing.set()
        with self.assertRaises(vrchat.Later):
            self.get()
        self.assertEqual(self.asked, [])

    def test_requests_are_spaced_out_and_one_at_a_time(self):
        vrchat.pacer = vrchat.Pacer()
        vrchat.pacer.GAP = 0.05
        times = []
        self.open = lambda request, timeout: (times.append(time.monotonic()), io.BytesIO(b"x"))[1]
        threads = [threading.Thread(target=self.get, args=(f"avtr_{n}",)) for n in range(5)]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        self.assertEqual(len(times), 5)
        self.assertGreaterEqual(min(b - a for a, b in zip(times, times[1:])), 0.04)


@unittest.skipUnless(os.name == "nt", "uses Windows speech to make test audio")
class Speech(unittest.TestCase):
    add_avatar = Basics.add_avatar
    """Windows reads sentences aloud into files; the recognizer has to get them."""

    @classmethod
    def setUpClass(cls):
        cls.model, cls.name = voice.load_model()

    def setUp(self):
        self.folder = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.folder)
        self.core = fake_core(self.folder)

    def hear(self, sentence):
        path = os.path.join(self.folder, "say.wav")
        script = (
            "Add-Type -AssemblyName System.Speech;"
            "$s=New-Object System.Speech.Synthesis.SpeechSynthesizer;"
            "$f=New-Object System.Speech.AudioFormat.SpeechAudioFormatInfo(16000,'Sixteen','Mono');"
            f"$s.SetOutputToWaveFile('{path}',$f);$s.Speak('{sentence}');$s.Dispose()")
        subprocess.run(["powershell", "-NoProfile", "-Command", script], check=True)
        phrases, unknown = voice.split_vocabulary(self.model, self.core.vocabulary())
        self.assertEqual(unknown, [])
        rec = voice.recognizer(self.model, phrases, 16000)
        heard = []
        with wave.open(path) as audio:
            data = audio.readframes(audio.getnframes()) + b"\0" * 32000
        for start in range(0, len(data), 8000):
            if rec.AcceptWaveform(data[start:start + 8000]):
                heard.append(voice.text_of(rec.Result()))
        heard.append(voice.text_of(rec.FinalResult()))
        return " ".join(filter(None, heard))

    def test_commands_are_heard(self):
        self.core.set_voice_name(self.add_avatar(2, "Two"), "fox")
        for sentence in ["computer wear fox", "computer glasses off", "computer heels on", "computer mini dress off",
                         "computer muscle tone fifty", "computer undo",
                         "computer muscle tone fifty percent", "computer set muscle tone to seventy"]:
            self.assertEqual(self.hear(sentence), sentence)

    def test_two_is_not_lost_to_its_soundalike(self):
        self.core.hear(self.hear("computer muscle tone two"))
        self.assertEqual([s[1] for s in self.core.sender.sent], [0.02])

    def test_game_commands_are_heard(self):
        app.Api(self.core).set_group("moves", True)
        app.Api(self.core).save_chat([{"say": "goodbye", "text": "Bye everyone"}], True)
        for sentence in ["computer take a photo", "computer size one and a half meters", "computer unmute",
                         "computer panic", "computer zoom fifty", "computer get smaller",
                         "computer turn left", "computer say goodbye"]:
            self.assertEqual(self.hear(sentence), sentence)

    def test_the_recognizer_knows_every_built_in_word(self):
        said = list(actions.EVERY_PHRASE) + [phrase for phrase, _, _ in actions.NUMBER_PHRASES]
        self.assertEqual(voice.split_vocabulary(self.model, said)[1], [])

    def test_chatter_is_ignored(self):
        before = len(self.core.sender.sent)
        for sentence in ["I was going to the store yesterday", "where did you get those from"]:
            self.core.hear(self.hear(sentence))
        self.assertEqual(len(self.core.sender.sent), before)


class FeedbackSounds(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.folder)
        self.core = fake_core(self.folder)
        self.played = []
        self.core.sound = self.played.append
        self.core.status["game"] = True
        self.core.settings.update({"sound_" + n: True for n in sounds.NAMES})

    def test_done_and_failed(self):
        self.core.hear("computer glasses on")
        self.core.hear("computer glasses on")
        self.assertEqual(self.played, ["done", "done"])
        self.core.history.clear()
        self.core.hear("computer undo")
        self.assertEqual(self.played[-1], "failed")

    def test_nothing_plays_unless_switched_on(self):
        self.core.settings.update({"sound_" + n: False for n in sounds.NAMES})
        self.core.hear("computer glasses on")
        self.core.missed()
        self.assertEqual(self.played, [])

    def test_vrchat_not_found_is_an_error_not_a_done(self):
        self.core.status["game"] = False
        self.core.hear("computer glasses on")
        self.assertEqual(self.played, ["error"])
        self.core.game_seen = True  # one slow answer doesn't count
        self.core.hear("computer glasses off")
        self.assertEqual(self.played, ["error", "done"])

    def test_heard_only_where_it_then_listens(self):
        self.core.hear("computer")
        self.assertEqual(self.played, [])
        self.core.settings.update(mode="stay", wait=25)
        before = time.time()
        self.core.hear("computer")
        self.assertEqual(self.played, ["heard"])
        self.assertAlmostEqual(self.core.awake_until - before, 25, delta=1)
        self.core.hear("glasses on")
        self.assertEqual(self.played, ["heard", "done"])

    def test_says_when_it_stops_listening(self):
        self.core.settings.update(mode="stay", wait=10)
        self.core.hear("computer")
        self.core.tick()
        self.assertEqual(self.played, ["heard"])
        self.core.awake_until = time.time() - 1
        self.core.tick(speaking=True)
        self.assertEqual(self.played, ["heard"])
        # Started in time, finished late: still counts.
        self.assertTrue(self.core.hear("glasses on", began=time.time() - 2))
        self.core.tick()
        self.core.tick()
        self.assertEqual(self.played, ["heard", "done", "asleep"])
        self.assertFalse(self.core.hear("glasses on"))

    def test_stop_listening(self):
        self.assertNotIn("stop listening", self.core.vocabulary())
        self.core.settings["mode"] = "stay"
        self.assertIn("stop listening", self.core.vocabulary())
        self.assertIn("computer stop listening", self.core.vocabulary())
        self.core.hear("computer")
        self.assertTrue(self.core.hear("stop listening"))
        self.assertEqual(self.played, ["heard", "asleep"])
        self.assertFalse(self.core.hear("glasses on"))
        self.core.tick()
        self.assertEqual(self.played, ["heard", "asleep"])
        self.core.hear("computer glasses on")  # the wake word still works
        app.Api(self.core).set_setting("listening", False)  # no sound for that
        self.assertEqual(self.played, ["heard", "asleep", "done"])
        self.assertFalse(self.core.window_open)

    def test_stay_awake_by_voice(self):
        self.core.hear("computer glasses on")
        self.assertIn("computer stay awake", self.core.vocabulary())
        self.assertNotIn("stay awake", self.core.vocabulary())
        self.core.hear("computer stay awake")
        self.assertEqual(self.core.settings["mode"], "stay")
        self.assertIn("glasses off", self.core.vocabulary())
        self.assertTrue(self.core.hear("glasses off"))
        self.core.hear("stay awake off")
        self.assertEqual(self.core.settings["mode"], "each")
        self.assertFalse(self.core.hear("glasses on"))
        self.assertEqual(self.played, ["done", "heard", "done", "asleep"])

    def test_stay_awake_commands_can_be_switched_off(self):
        app.Api(self.core).set_setting("stay_commands", False)
        self.assertNotIn("computer stay awake", self.core.vocabulary())
        self.core.hear("computer stay awake")
        self.assertEqual(self.core.settings["mode"], "each")

    def test_no_time_limit(self):
        self.core.settings.update(mode="stay", wait=1, forever=True)
        self.core.hear("computer")
        with mock.patch("time.time", return_value=time.time() + 100000):
            self.core.tick()
            self.assertTrue(self.core.hear("glasses on"))
        self.core.hear("stop listening")
        self.assertFalse(self.core.hear("glasses off"))
        results = [entry["result"] for entry in self.core.log]
        self.assertEqual((results[-1], results[0]), ("Started listening", "Stopped listening"))

    def test_sizes_said_the_usual_way(self):
        heights = actions.heights()
        for said, metres in [("one seventy eight", 1.78), ("one oh five", 1.05), ("two ten", 2.1),
                             ("one point seven eight", 1.78), ("one point five", 1.5), ("twenty", 20.0),
                             ("one hundred", 100.0), ("one and a half", 1.5)]:
            self.assertAlmostEqual(heights[said], metres, msg=said)

    def test_system_default_mic_follows_windows(self):
        self.core.settings["mic"] = ""
        ears = voice.Voice(self.core)
        now = ["Desk mic"]

        def tick():  # every look is "a while" after the last one
            tick.at += 5
            return tick.at
        tick.at = 0

        class Stream:
            def __init__(self, **options):
                pass

            def __enter__(self):
                now[0] = "Headset mic"  # Windows moves the default while we listen

            def __exit__(self, *error):
                pass

        with mock.patch.object(voice.devices, "windows_default", lambda kind: now[0]), \
                mock.patch.object(voice.devices, "mapper", return_value=1), \
                mock.patch.object(voice.sounddevice, "RawInputStream", Stream), \
                mock.patch.object(voice.time, "monotonic", tick):
            self.assertEqual(voice.default_microphone(), "Desk mic")
            ears.listen(None)  # returns, so that run() opens the new one
            self.assertEqual(voice.default_microphone(), "Headset mic")

    def test_waits_no_longer_than_thirty_seconds(self):
        self.core.settings.update(mode="stay", wait=500)
        before = time.time()
        self.core.hear("computer")
        self.assertLess(self.core.awake_until - before, 31)
        self.core.awake_until = time.time() - 1
        self.assertFalse(self.core.hear("glasses on"))

    def test_not_understood_after_the_wake_word(self):
        self.core.missed()
        self.assertEqual(self.played, ["failed"])
        self.assertEqual(self.core.sender.sent, [])
        self.assertIn("catch", self.core.log[0]["result"])
        self.core.missed(version=self.core.version - 1)  # heard before a change
        self.core.settings["listening"] = False
        self.core.missed()
        self.assertEqual(self.played, ["failed"])

    def test_telling_a_missed_command_from_other_talk(self):
        def result(*words):
            return json.dumps({"result": [{"word": w, "conf": c} for w, c in words]})
        said = ("computer", 1.0), ("[unk]", 1.0)
        self.assertTrue(voice.missed(result(*said), "computer"))
        self.assertTrue(voice.missed(result(("hey", 1.0), ("jarvis", 1.0), ("on", 0.2)), "hey jarvis"))
        self.assertFalse(voice.missed(result(("computer", 1.0)), "computer"))
        self.assertFalse(voice.missed(result(("computer", 0.3), ("[unk]", 1.0)), "computer"))
        self.assertFalse(voice.missed(result(("[unk]", 1.0), ("computer", 1.0)), "computer"))
        self.assertFalse(voice.missed(json.dumps({"text": ""}), "computer"))

    def test_refused_avatar_switch(self):
        self.core.pending = {"id": "x", "name": "Other", "until": 0}
        self.core.check_pending()
        self.assertEqual(self.played, ["failed"])

    def test_settings_are_kept_in_range(self):
        api = app.Api(self.core)
        for key, sent, kept in [("wait", 99, 30), ("wait", 0, 1), ("volume", 250, 100), ("volume", -5, 0)]:
            self.assertTrue(api.set_setting(key, sent))
            self.assertEqual(self.core.settings[key], kept)
        self.assertFalse(api.set_setting("wait", True))
        self.assertFalse(api.set_setting("volume", "loud"))
        self.assertFalse(api.set_setting("sound_done", 1))
        version = self.core.version
        api.set_setting("sound_done", False)
        self.assertEqual(self.core.version, version)  # no need to restart listening

    def test_play_buttons(self):
        self.core.settings["sound_done"] = False
        api = app.Api(self.core)
        api.play_sound("done")
        api.play_sound("../../secrets")
        self.assertEqual(self.played, ["done"])

    def test_every_sound_loads_and_never_clips(self):
        for name in sounds.NAMES:
            data, rate, channels = sounds.load(name, 100)
            self.assertEqual((rate, channels), (48000, 2))
            self.assertGreater(max(data), 8000)
            self.assertLess(max(map(abs, data)), 32767)
            self.assertEqual(max(map(abs, sounds.load(name, 0)[0])), 0)

    def test_a_missing_output_is_reported_not_replaced(self):
        self.core.settings["speaker"] = "No such speakers"
        with mock.patch.object(sounds.sounddevice, "query_devices", return_value=[]), \
                mock.patch.object(sounds.sounddevice, "RawOutputStream") as stream:
            sounds.Player(self.core).play("done")
        stream.assert_not_called()
        self.assertIn("No such speakers", self.core.status["sound"])


def words(*said):
    """A Vosk result: (word, confidence, starts, ends) each."""
    return json.dumps({"text": " ".join(w[0] for w in said),
                       "result": [{"word": w, "conf": c, "start": s, "end": e} for w, c, s, e in said]})


class SecondTry(unittest.TestCase):
    PHRASES = {"glasses on", "glasses off", "lock", "unlock", "atlas seven", "nova seven", "nova six",
               "muscle tone fifty", "set muscle tone to fifty percent", "muscle tone fifty two",
               "size one seventy eight", "stop listening", "undo", "zoom in", "pose radial"}
    UNSURE = words(("computer", 1, 0.2, 0.7), ("[unk]", 1, 0.8, 1.4))

    def setUp(self):
        self.folder = tempfile.mkdtemp()
        self.addCleanup(shutil.rmtree, self.folder)
        self.core = fake_core(self.folder)
        self.core.status["game"] = True
        self.core.settings["whisper"] = True
        self.ears = voice.Voice(self.core)
        self.heard = []  # what Whisper was given
        self.answer = "glasses on"
        test = self

        class Ear:
            def command(self, sound, wake, phrases, rough=""):
                test.heard.append((sound, wake, phrases, rough))
                return test.answer
        self.ears.ear = Ear()

    def say(self, result, pieces=6):
        class Rec:
            def __init__(self):
                self.left = pieces

            def AcceptWaveform(self, chunk):
                self.left -= 1
                return self.left == 0

            def Result(self):
                return result

            def PartialResult(self):
                return '{"partial": "computer"}'
        rec = Rec()
        for number in range(pieces):
            self.ears.feed(rec, bytes([number]) * 8000, self.core.version)

    def match(self, text, wake="computer"):
        return secondtry.match(text, wake, self.PHRASES)

    def test_reads_what_whisper_writes(self):
        for text, wanted in [("Computer, glasses on.", "glasses on"), ("computer Glasses off!", "glasses off"),
                             ("Computer, Nova 7", "nova seven"), ("Computer, muscle tone 50%", "muscle tone fifty"),
                             ("Computer set muscle tone 50", "muscle tone fifty"),
                             ("Computer, muscle tone to fifty", "muscle tone fifty"),
                             ("Computer, muscle tone 52", "muscle tone fifty two"),
                             ("Computer, size 1.78", "size one seventy eight"),
                             ("Computer size 178.", "size one seventy eight"),
                             ("Computor, unlock", "unlock"), ("Computer, pose radials", "pose radial")]:
            self.assertEqual(self.match(text), wanted, text)
        self.assertEqual(secondtry.match("Jar vis, lock", "jarvis", self.PHRASES), "lock")

    def test_never_guesses_between_opposites_or_from_talk(self):
        for text in ["", "glasses on", "computer", "computer glasses", "computer nova eight", "computer glasses of",
                     "computer relock", "computer undo my shoelace for me", "computer what did he just say",
                     "i love this computer glasses on", "computer zoom", "computer size 1.87",
                     "computer muscle tone fifteen"]:
            self.assertEqual(self.match(text), "", text)
        self.assertEqual(secondtry.match("computer unlock glasses", "computer", {"lock glasses"}), "")
        self.assertEqual(secondtry.match("computer glasses", "computer", {"glasses off"}), "")

    def test_extra_words_never_become_a_command(self):
        said = {"take a timed photo", "say good morning", "glasses", "glasses on", "stay awake", "unmute",
                "take a photo"}
        for text in ["computer dont take a timed photo", "computer don't say good morning", "computer glasses of",
                     "computer stay awake of", "can computer take a photo", "my computer unmute",
                     "a computer unmute", "computer unmute please", "computer take photo now"]:
            self.assertEqual(secondtry.match(text, "computer", said), "", text)
        self.assertEqual(secondtry.match("Computer, take a timed photo.", "computer", said), "take a timed photo")
        self.assertEqual(secondtry.match("Com puter glasses", "computer", said), "glasses")
        self.assertEqual(secondtry.match("computer rain bow on", "computer", {"rainbow on"}), "rainbow on")

    def test_small_sizes_stay_small(self):
        said = {"size twenty five meters", "size five meters", "size zero point two five meters",
                "size zero point five meters"}
        for text, wanted in [("computer size .25 meters", "size zero point two five meters"),
                             ("computer size 0.25 meters", "size zero point two five meters"),
                             ("computer size .5 meters", "size zero point five meters"),
                             ("computer size 25 meters", "size twenty five meters")]:
            self.assertEqual(secondtry.match(text, "computer", said), wanted, text)
        self.assertEqual(secondtry.match("computer size .25 meters", "computer", {"size twenty five meters"}), "")

    def test_two_names_that_sound_alike_need_the_exact_one(self):
        said = {"eye liner on", "eyeliner on"}
        self.assertEqual(secondtry.match("computer eyeliner on", "computer", said), "eyeliner on")
        self.assertEqual(secondtry.match("computer eye liner on", "computer", said), "eye liner on")
        self.assertEqual(secondtry.match("computer eye liners on", "computer", said), "")
        self.assertEqual(secondtry.match("computer eye li ner on", "computer", said), "")

    def test_switched_off_while_listening(self):
        def slow(*_):
            self.core.settings["whisper"] = False
            return "glasses on"
        self.ears.ear.command = slow
        self.say(self.UNSURE)
        self.assertEqual(self.core.sender.sent, [])

    def test_no_sound_kept_without_whisper(self):
        self.core.settings["whisper"], self.ears.ear = False, None
        self.say(self.UNSURE)
        self.say(words(("computer", 1, 0, 1)), pieces=60)
        self.assertEqual(len(self.ears.audio), 0)

    def test_a_missing_file_never_goes_online(self):
        real = os.path.isfile
        for name in secondtry.FILES:
            with mock.patch.object(secondtry.os.path, "isfile",
                                   lambda path: not path.endswith(name) and real(path)):
                self.assertRaises(RuntimeError, secondtry.load)

    def test_hint_puts_what_vosk_half_heard_first(self):
        said = secondtry.hint("computer", self.PHRASES, "computer [unk] tone [unk]")
        self.assertTrue(said.startswith("computer, muscle tone, "), said)
        self.assertEqual(said.count("glasses"), 1)

    def test_only_heard_when_the_wake_word_was(self):
        self.say(words(("[unk]", 1, 0, 1)))
        self.say(words(("computer", 0.3, 0, 1), ("[unk]", 1, 1, 2)))
        self.say(words(("computer", 1, 0, 1)) .replace('"computer"', '"[unk]"'))
        self.assertEqual(self.heard, [])
        self.assertEqual(self.core.sender.sent, [])
        self.say(self.UNSURE)
        self.assertEqual(len(self.heard), 1)
        self.assertEqual(self.heard[0][1], "computer")
        self.assertIn("glasses on", self.heard[0][2])
        self.assertNotIn("computer glasses on", self.heard[0][2])
        self.assertEqual(len(self.core.sender.sent), 1)
        self.assertEqual(self.core.log[0]["said"], "computer glasses on (second try)")

    def test_word_salad_from_vosk_gets_a_second_try(self):
        salad = words(("computer", 1, 0, 1), ("heels", 1, 1, 1.4), ("lock", 1, 1.4, 2))
        self.say(salad)
        self.assertEqual(len(self.heard), 1)
        self.assertEqual(self.core.log[0]["said"], "computer glasses on (second try)")
        self.answer, before = "", len(self.core.sender.sent)
        self.say(salad)  # Whisper can't tell either: exactly what happened before
        self.assertEqual(len(self.core.sender.sent), before)
        self.assertEqual(self.core.heard, "computer glasses on")
        self.core.settings["whisper"], self.ears.ear = False, None
        self.say(salad)
        self.assertEqual(len(self.heard), 2)

    def test_vosk_sure_never_asks(self):
        self.say(words(("computer", 1, 0, 1), ("heels", 1, 1, 2), ("on", 1, 2, 2.5)))
        self.assertEqual(self.heard, [])
        self.assertNotIn("second try", self.core.log[0]["said"])

    def test_switched_off_changes_nothing(self):
        self.core.settings.update(whisper=False, sound_failed=True)
        self.say(self.UNSURE)
        self.assertEqual(self.heard, [])
        self.assertEqual(self.core.sender.sent, [])
        self.assertIn("catch", self.core.log[0]["result"])
        self.ears.prepare_ear()
        self.assertIsNone(self.ears.ear)

    def test_whisper_not_sure_either(self):
        self.answer = ""
        self.core.settings["sound_failed"] = True
        self.say(self.UNSURE)
        self.assertEqual(self.core.sender.sent, [])
        self.assertIn("catch", self.core.log[0]["result"])

    def test_leaves_out_someone_who_spoke_before_you(self):
        quarter = 8000  # bytes in a quarter second
        # A pause before the wake word at 1.0 s: only sound from just before it.
        self.say(words(("[unk]", 1, 0.0, 0.5), ("computer", 1, 1.0, 1.3), ("[unk]", 1, 1.3, 1.5)))
        self.assertEqual(len(self.heard[-1][0]), int((1.5 - 0.8) * 32000))
        # Run straight on from the words before it: all of it, so talk about commands stays talk.
        self.say(words(("[unk]", 1, 0.0, 0.95), ("computer", 1, 1.0, 1.3), ("[unk]", 1, 1.3, 1.5)))
        self.assertEqual(len(self.heard[-1][0]), 6 * quarter)

    def test_keeps_only_the_last_ten_seconds(self):
        self.say(self.UNSURE, pieces=60)
        self.assertEqual(len(self.heard[0][0]), voice.KEPT * 8000)

    def test_heard_before_a_change_is_dropped(self):
        self.assertFalse(self.ears.second_try(self.UNSURE, self.core.version - 1))
        self.assertEqual(self.heard, [])

    def test_a_broken_whisper_leaves_voice_working(self):
        def fall_over(*_):
            raise RuntimeError("no memory")
        self.ears.ear.command = fall_over
        self.say(self.UNSURE)
        self.assertIn("no memory", self.core.status["whisper"])
        self.assertIsNone(self.ears.ear)
        with mock.patch.object(voice.secondtry, "load") as load:
            self.ears.prepare_ear()  # doesn't keep trying
            load.assert_not_called()
            self.core.settings["whisper"] = False
            self.ears.prepare_ear()
            self.core.settings["whisper"] = True
            self.ears.prepare_ear()  # off and on again does
            load.assert_called_once()
        self.assertEqual(self.core.status["whisper"], "")

    def test_off_until_you_tick_it(self):
        fresh = core_module.Core(os.path.join(self.folder, "new"), FakeSender())
        self.assertFalse(fresh.settings["whisper"])
        api = app.Api(self.core)
        self.assertTrue(api.set_setting("whisper", False))
        self.assertFalse(api.set_setting("whisper", "yes"))

    @unittest.skipUnless(os.path.isfile(os.path.join(secondtry.MODEL, "model.bin")), "no Whisper model")
    def test_the_real_model_hears_nothing_in_silence(self):
        ear = secondtry.load()
        self.assertEqual(ear.command(bytes(64000), "computer", self.PHRASES), "")


if __name__ == "__main__":
    unittest.main()
