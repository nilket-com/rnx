"""Compare a layout pair's observed product call edges and conditional branches."""
from collections import Counter, defaultdict
from hashlib import sha256
from pathlib import Path
from bisect import bisect_right
import argparse
import json
import re
import subprocess

OBJECTS = {"/run/rnx-route/rnx", "/run/rnx-route/libengine_image.so", "???"}

def paths(path, starts):
    lines = path.read_text().splitlines()
    names = {}
    for line in lines:
        m = re.fullmatch(r"c?(fn|ob)=\((\d+)\) (.+)", line)
        if m:
            names[m[1], m[2]] = m[3]
    edges = Counter()
    branches = defaultdict(Counter)
    reached = set()
    obj = target_obj = fn = callee = pending = None
    pc = 0
    for line in lines:
        m = re.fullmatch(r"(c?)(fn|ob)=\((\d+)\)(?: .*)?", line)
        if m:
            name = names[m[2], m[3]]
            if m[2] == "ob":
                if m[1]:
                    target_obj = name
                else:
                    obj = target_obj = name
            elif m[1]:
                callee = name
            else:
                fn = name
                target_obj = obj
            continue
        if line.startswith("calls="):
            if obj in OBJECTS or target_obj in OBJECTS:
                edges[fn, callee] += int(line[6:].split()[0])
            target_obj = obj
        elif line.startswith("jcnd="):
            pending = tuple(map(int, line[5:].split()[0].split("/")))
        elif m := re.match(r"^(0x[0-9a-f]+|[+-]\d+|\*|\d+) ", line):
            loc = m[1]
            if loc.startswith(("+", "-")):
                pc += int(loc)
            elif loc != "*":
                pc = int(loc, 0)
            if obj in OBJECTS:
                reached.add(fn)
                if pending:
                    for index, count in enumerate(pending):
                        start = starts[obj][bisect_right(starts[obj], pc) - 1] if obj in starts else 0
                        branches[fn, start][pc-start, index] += count
            pending = None
    # Callgrind names unregistered native code by its address. Preserve the
    # relative ordering of the generated functions, never the load address.
    anon = sorted((fn for fn in reached if re.fullmatch("0x[0-9a-f]+",fn)), key=lambda s:int(s,16))
    normalized = {fn:f"anonymous-{i}" for i,fn in enumerate(anon)}
    def name(fn):
        return normalized.get(fn,fn)
    by_function = defaultdict(list)
    for (fn, start), sites in branches.items():
        by_function[name(fn)].append([v for _,v in sorted(sites.items())])
    return {
        "reached": sorted(name(fn) for fn in reached),
        "calls": sorted((name(a),name(b),v) for (a,b),v in edges.items()),
        "branches": {fn:sorted(instances) for fn,instances in by_function.items()},
    }

def symbols(path):
    output = subprocess.check_output(["nm", "-C", "--defined-only", path],text=True)
    return {f[2]:int(f[0],16) for line in output.splitlines()
            if len(f:=line.split(maxsplit=2))==3 and f[1] in ("T","t")}

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory",type=Path)
    parser.add_argument("--cold-symbol")
    args = parser.parse_args()
    root = args.directory
    def read(p): return json.loads(p.read_bytes())
    pair = read(root/"pair/RESULT.json")
    a,b = (symbols(build["engine_binary"]) for build in pair["builds"])
    moved = sum(a[f]!=b[f] for f in a.keys() & b.keys())
    tables = []
    for build in pair["builds"]:
        table = {}
        for obj, key in [("/run/rnx-route/rnx","binary"),("/run/rnx-route/libengine_image.so","engine_binary")]:
            nm = subprocess.check_output(["nm","-n","--defined-only",build[key]],text=True)
            table[obj] = [int(f[0],16) for line in nm.splitlines() if len(f:=line.split(maxsplit=2))==3 and f[1] in ("T","t","w","W")]
        tables.append(table)
    moved_executed = set()
    checks, failures = [], []
    measurement = read(root/"vectors/RESULT.json")
    assert measurement["status"]=="PASS"
    for path in map(Path,measurement["records"]):
        row = read(path)
        if row["role"]!="baseline" or row["policy"]!="on":
            continue
        left = path.parent
        right = left.with_name(left.name.removesuffix("-baseline")+"-candidate")
        for file in ("program.stdout","program.stderr","program.rn"):
            if (left/file).read_bytes()!=(right/file).read_bytes():
                failures.append([left.name,file])
        bounds=[read(d/"GDB.json") for d in (left,right)]
        for key in ("entries","returns","armed","split","exit","errors"):
            if bounds[0][key]!=bounds[1][key]:
                failures.append([left.name,key])
        for part in (1,2):
            profiles=[paths(d/f"map.callgrind.{part}", t) for d,t in zip((left,right),tables)]
            moved_executed.update(fn for fn in profiles[0]["reached"] if fn in a and fn in b and a[fn] != b[fn])
            for key in ("reached","calls","branches"):
                evidence = [sha256(json.dumps(p[key],sort_keys=True).encode()).hexdigest() for p in profiles]
                checks.append([left.name,part,key,*evidence])
                if evidence[0]!=evidence[1]:
                    x,y = [p[key] for p in profiles]
                    differences = (sorted(f for f in x.keys()|y.keys() if x.get(f)!=y.get(f)) if key=="branches"
                                   else sorted(set(x)^set(y)))
                    failures.append([left.name,part,key,len(differences),differences[:12]])
            if args.cold_symbol and any(args.cold_symbol in p["reached"] for p in profiles):
                failures.append([left.name,part,"cold function executed"])
    if len(checks)!=96 or not moved_executed:
        failures.append(["coverage",len(checks),moved])
    result = dict(status="FAIL" if failures else "PASS",moved_symbols=moved,moved_reached_symbols=sorted(moved_executed),checks=checks,failures=failures)
    (root/"paths.json").write_text(json.dumps(result,indent=2)+"\n")
    print(result["status"],root/"paths.json")
    raise SystemExit(bool(failures))

if __name__=="__main__":
    main()
