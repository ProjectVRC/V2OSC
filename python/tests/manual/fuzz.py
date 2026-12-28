"""Random save orders on pretend avatars. Args: first seed, last seed."""
import json, os, random, shutil, sys, tempfile, copy
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))); sys.dont_write_bytecode = True
import core as C

class Quiet:
    def send(self, *a): pass

IDS = ["avtr_00000000-0000-0000-0000-00000000000%d" % n for n in (1, 2)]
PARAMS = [
    [("Toggle/A/Hat", "Bool"), ("Toggle/A/Shoes", "Bool"), ("Toggle/A/Cape", "Bool"),
     ("Go/Extra", "Bool"), ("Outfit", "Int"), ("Radial/M/Tone", "Float")],
    [("Toggle/A/Hat", "Bool"), ("Toggle/B/Hat", "Bool"), ("Toggle/B/Shoes", "Bool"),
     ("Go/Extra", "Bool"), ("Outfit", "Int"), ("Radial/M/Tone", "Float")]]
WORDS = ["Hat", "Shoes", "Cape", "Gown", "Blue", "Red"]

def make():
    folder = tempfile.mkdtemp()
    core = C.Core(os.path.join(folder, "data"), Quiet())
    core.files = {}
    for avatar_id, params in zip(IDS, PARAMS):
        path = os.path.join(folder, avatar_id + ".json")
        with open(path, "w") as handle:
            json.dump({"id": avatar_id, "name": avatar_id[-1], "parameters": [
                {"name": n, "input": {"address": "/avatar/parameters/" + n, "type": t}} for n, t in params]}, handle)
        core.files[avatar_id] = path
    return folder, core

def load(core, avatar_id):
    rows = core.build_controls(core.load_avatar(avatar_id))
    return rows, core.editor_presets(avatar_id, C.active(rows))

def seen(core):
    result = []
    for avatar_id in IDS:
        rows, presets = load(core, avatar_id)
        result.append(sorted((c["param"], c["name"], tuple(c["also"]), c["use"], c["removed"],
                              bool(c.get("shared"))) for c in rows))
        result.append(sorted((p["name"], bool(p.get("global")),
                              tuple(sorted((s["param"], repr(s["value"])) for s in p["steps"])),
                              tuple(sorted((s["param"], repr(s["value"])) for s in p.get("elsewhere", []))))
                             for p in presets))
    return result

def value(rng, kind):
    if kind == "Float": return {"value": rng.choice([0.0, 0.5, 1.0])}
    if kind == "Int": return {"value": rng.randrange(4), "int": True}
    return {"value": rng.random() < .5}

def edit(rng, core, avatar_id, log):
    rows, presets = load(core, avatar_id)
    types = {p["param"]: p["type"] for p in core.load_avatar(avatar_id)["params"]}
    for _ in range(rng.randrange(1, 4)):
        what = rng.choice(["rename", "also", "remove", "restore", "share", "unshare", "add", "delete",
                           "preset", "step", "global", "drop"])
        row = rng.choice(rows) if rows else None
        if what == "rename" and row: row["name"] = rng.choice(WORDS)
        elif what == "also" and row: row["also"] = [rng.choice(WORDS).lower()]
        elif what == "remove" and row and not row["custom"]: row["removed"] = True
        elif what == "restore" and row: row["removed"] = False
        elif what == "share" and row: row["shared"] = True
        elif what == "unshare" and row: row["shared"] = False
        elif what == "add":
            free = [p for p in types if p not in {r["param"] for r in rows}]
            if not free: continue
            row = {"param": rng.choice(free), "name": rng.choice(WORDS), "also": [], "menu": "Added",
                   "use": True, "custom": True}
            row["type"] = types[row["param"]]; rows.append(row)
        elif what == "delete" and row and row["custom"]: rows.remove(row)
        elif what == "preset":
            live = C.active(rows)
            if live:
                picks = rng.sample(live, min(len(live), 2))
                presets.append({"name": rng.choice(WORDS) + " set", "also": [], "global": rng.random() < .7,
                                "steps": [{"param": c["param"], **value(rng, types[c["param"]])} for c in picks]})
        elif what == "step" and presets and C.active(rows):
            preset, c = rng.choice(presets), rng.choice(C.active(rows))
            preset["steps"] = [s for s in preset["steps"] if s["param"] != c["param"]]
            if rng.random() < .7: preset["steps"].append({"param": c["param"], **value(rng, types[c["param"]])})
        elif what == "global" and presets:
            preset = rng.choice(presets); preset["global"] = not preset.get("global")
        elif what == "drop" and presets: presets.remove(rng.choice(presets))
        else: continue
        log.append((avatar_id[-1], what, row and row.get("param")))
    presets = [p for p in presets if p["steps"] or (p.get("global") and p.get("elsewhere"))]
    core.save_setup(avatar_id, rows, presets)
    log.append((avatar_id[-1], "SAVE"))

failures = {}
for seed in range(int(sys.argv[1]), int(sys.argv[2])):
    rng = random.Random(seed)
    folder, core = make()
    log = []
    try:
        for step in range(6):
            edit(rng, core, rng.choice(IDS), log)
            for avatar_id in IDS:  # press Save without touching anything
                before = seen(core)
                core.save_setup(avatar_id, *load(core, avatar_id))
                after = seen(core)
                if before != after:
                    index = next(i for i in range(4) if before[i] != after[i])
                    kind = ("controls" if index % 2 == 0 else "presets", index // 2 + 1, avatar_id[-1])
                    gone = [x for x in before[index] if x not in after[index]]
                    new = [x for x in after[index] if x not in before[index]]
                    failures.setdefault(kind[0], []).append((len(log), seed, kind, gone, new, list(log)))
                    raise StopIteration
    except StopIteration:
        pass
    finally:
        shutil.rmtree(folder, True)
for kind, found in failures.items():
    print(kind, len(found), "of", int(sys.argv[2]) - int(sys.argv[1]))
    length, seed, where, gone, new, log = min(found)
    print(" shortest: seed", seed, where, "\n  gone", gone[:3], "\n  new ", new[:3])
    for line in log: print("   ", line)
print("done", "clean" if not failures else "")
