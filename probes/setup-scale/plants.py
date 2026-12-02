"""Run the frozen controls on the same instrumented ELF with the real phase meter."""
from hashlib import sha256
import argparse
import json
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TOOLS = ROOT / "tools/column"

def replace_once(source, old, new):
    if source.count(old) != 1:
        raise ValueError(f"observer changed at {old}")
    return source.replace(old, new)

def read(path):
    return json.loads(path.read_bytes())

def write(path, data):
    path.write_text(json.dumps(data, indent=2) + "\n")

def install_observer(directory):
    shutil.copy2(TOOLS / "old_path_child.py", directory)
    gdb = (TOOLS / "old_path_gdb.py").read_text()
    start = "\t\t\tgdb.execute('monitor instrumentation on')"
    inject = '''
            for key, word in config["calibration_words"].items():
                pointer = int(gdb.parse_and_eval("(unsigned long)&" + key))
                data = struct.pack("<Q", word)
                guest = gdb.selected_inferior()
                if bytes(guest.read_memory(pointer, 8)) != bytes(8):
                    raise ValueError("nonzero initial calibration input")
                guest.write_memory(pointer, data)
                if bytes(guest.read_memory(pointer, 8)) != data:
                    raise ValueError("calibration input read-back failed")
            state["calibration_words"] = config["calibration_words"]
'''.replace("    ", "\t")
    (directory / "old_path_gdb.py").write_text(replace_once(gdb, start, inject + start))
    vectors = (TOOLS / "fixed_route_vectors.py").read_text()
    vectors = replace_once(vectors, "root=Path(__file__).resolve().parents[2]", f"root=Path({str(ROOT)!r})")
    start = "   atomic_json(d/'CONFIG.json',cfg)"
    vectors = replace_once(vectors, start, """   words=json.loads((out.parent/'words.json').read_text())
   choose=words[str(n)] if kind=='shared_rows' and policy=='on' and role=='candidate' else [0,0]
   cfg['calibration_words']=dict(zip(['RNX_CAL_SETUP','RNX_CAL_EXEC'],choose))
""" + start)
    vectors = replace_once(vectors, "str(root/'tools/column/old_path_child.py')",
                           "str(Path(__file__).with_name('old_path_child.py'))")
    (directory / "fixed_route_vectors.py").write_text(vectors)

def capture(root, build, case, words, scorer, valgrind):
    folder = root / case
    (folder / "pair").mkdir(parents=True)
    write(folder / "words.json", words)
    pair = folder / "pair/RESULT.json"
    write(pair, {"status": "PASS", "builds": [dict(build, role=r) for r in ("baseline", "candidate")]})
    with (folder / "capture.log").open("x") as log:
        subprocess.run([sys.executable, "-B", root / "fixed_route_vectors.py", "--capture-only",
                        "--native-phases", "--out", folder / "vectors", "--build-receipt", pair,
                        "--valgrind-root", valgrind], check=True, stdout=log, stderr=subprocess.STDOUT)
    sys.path.insert(0, str(ROOT / "rune/tools/xtask/measure"))
    import callgrind
    proof = []
    for size in (1, 5):
        profiles = []
        for role in ("baseline", "candidate"):
            arm = folder / "vectors" / f"shared_rows-on-{size}-{role}"
            expected = words[str(size)] if role == "candidate" else [0, 0]
            assert read(arm / "GDB.json")["calibration_words"] == dict(zip(("RNX_CAL_SETUP", "RNX_CAL_EXEC"), expected))
            profiles.append(read(arm / "RESULT.json")["phases"])
        for index, phase in enumerate(("setup","execution")):
            measures = []
            for part in profiles:
                entry = part[phase]
                profile = Path(entry["profile"])
                assert sha256(profile.read_bytes()).hexdigest() == entry["profile_sha256"]
                parsed = callgrind.parse(profile)
                helper, = (r for name,r in parsed["functions"].items() if name.endswith("::setup_scale_work"))
                assert helper["calls"] == 1
                a = entry["accounting"]
                measures.append((helper["self_Ir"], a["rnx_Ir"] + a["other_Ir"]))
            deltas = [b-a for a,b in zip(*measures)]
            expected = 2 * words[str(size)][index]
            assert deltas == [expected,expected], (case, size, phase, expected, measures)
            proof.append({"size":size,"phase":phase,"trips":expected//2,"helper_and_W":measures,"deltas":deltas})
    write(folder / "profile-proof.json", proof)
    subprocess.run([scorer, folder], check=True)
    result = read(folder / "score.json")
    return next(r for r in result["rows"] if (r["kind"],r["metric"],r["mode"]) == ("shared_rows","W","on"))

def main():
    p = argparse.ArgumentParser(description=__doc__)
    for arg in ("directory", "build_receipt", "scorer", "valgrind"):
        p.add_argument(arg, type=Path)
    args = p.parse_args()
    root = args.directory.resolve()
    root.mkdir()
    install_observer(root)
    build = read(args.build_receipt)["builds"][1]
    zero = {"1":[0,0], "5":[0,0]}
    case = lambda name, words: capture(root, build, name, words, args.scorer.resolve(), args.valgrind.resolve())
    control = case("control", zero)
    base = control["phases"]
    assert control["pass_all"] and all(x["delta"] == 0 for phase in ("setup","execution") for x in base[phase])
    fixed, second, growth = (x["allowance"] for x in base["setup"])
    execution = base["execution"][0]["allowance"]
    assert fixed == second and min(fixed, execution) > 0
    growth_trips = growth // 2 + 1
    for name, words, setup_delta, exec_delta, setup_pass, exec_pass in [
        ("fixed", {"1":[fixed,0], "5":[fixed,0]}, [2*fixed,2*fixed,0], [0,0], [False,False,True], True),
        ("growth", {"1":[0,0], "5":[growth_trips,0]}, [0,2*growth_trips,2*growth_trips], [0,0],
         [True, 2*growth_trips<=second, False], True),
        ("execution", {"1":[0,0], "5":[0,execution]}, [0,0,0], [2*execution,2*execution], [True]*3, False),
    ]:
        row = case(name, words)
        phases = row["phases"]
        assert not row["pass_all"], name
        assert [x["delta"] for x in phases["setup"]] == setup_delta, name
        assert [x["delta"] for x in phases["execution"]] == exec_delta, name
        assert [x["pass"] for x in phases["setup"]] == setup_pass, name
        assert phases["execution"][0]["pass"] == exec_pass, name
    write(root / "RESULT.json", {"status":"PASS", "fixed":fixed, "growth":growth_trips, "execution":execution})

if __name__ == "__main__":
    main()
