"""Apply one precommitted calibration variant to a disposable base export."""
from pathlib import Path
import argparse
import subprocess

BASE = "fd75cf0f33a6f313e1111b5e5cbe1b21f0b8e35f"
LAYOUT = {"training-link": 202612021, "reserve-link": 202612022}
PADDING = {"training-cold": ("rnx_engine_run_file_v1", 173),
           "reserve-cold": ("rnx_engine_handles_v2", 349)}

def replace(file, old, new):
    text = file.read_text()
    if text.count(old) != 1:
        raise ValueError(f"ambiguous calibration site in {file}")
    file.write_text(text.replace(old, new))

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("variant", choices=[*LAYOUT, *PADDING, "plant"])
    parser.add_argument("tree", type=Path)
    args = parser.parse_args()
    tree, variant = args.tree.resolve(), args.variant
    if (subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=tree, text=True).strip() != BASE
        or subprocess.check_output(["git", "status", "--porcelain"], cwd=tree)):
        raise ValueError("a clean disposable worktree of the published base is required")
    if variant in LAYOUT:
        file = tree / "engine/launcher/installed/image.sh"
        tail = '-L "native=$work"'
        replace(file, tail, tail + f" -C link-arg=-Wl,--shuffle-sections=.text.*={LAYOUT[variant]}")
    elif variant in PADDING:
        file = tree / "engine/image/src/lib.rs"
        name, n = PADDING[variant]
        start = file.read_text().index(f'fn {name}(')
        signature = file.read_text()[start:].split(" {\n", 1)[0] + " {\n"
        replace(file, signature, signature +
                f'\tunsafe {{ core::arch::asm!(".rept {n}", "nop", ".endr", options(nostack, preserves_flags)); }}\n')
    else:
        file = tree / "rune/crates/rune/src/experimental_core/execute.rs"
        declarations = (Path(__file__).parent / "plant.rs.in").read_text()
        # The executor forbids unsafe code. Only the scratch crate root owns
        # this assembly routine; the measured call sites remain in the executor.
        crate = tree / 'rune/crates/rune/src/lib.rs'
        crate.write_text(crate.read_text() + '\n' + declarations)
        imports = 'use crate::{setup_scale_work, RNX_CAL_SETUP, RNX_CAL_EXEC};'
        replace(file, 'fn error(kind: ErrorKind)', imports + '\n\nfn error(kind: ErrorKind)')
        start = 'pub fn invoke(self, work: usize) -> core::result::Result<Root, Failure> {'
        replace(file, start, start + '\n\t\tsetup_scale_work(&RNX_CAL_SETUP);')
        start = 'self.enter(code, store, function, args, None).map_err'
        replace(file, start, 'setup_scale_work(&RNX_CAL_EXEC);\n\t\t\t' + start)

if __name__ == "__main__":
    main()
