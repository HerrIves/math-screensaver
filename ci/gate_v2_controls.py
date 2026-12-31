"""Generate and validate an ephemeral, explicitly injected shader fault.

Never changes a branch or pushes the synthetic commit. A negative-control
success means the intended performance regression was detected, not that the
mutant was accepted.
"""
import argparse
import hashlib
import json
from pathlib import Path
import tempfile

import perf_gate_v2_driver as legacy
from perf_gate_v2 import FIXED
from perf_gate_v2_run import material_inventory

SOURCE="f88cc7f5f2d016000332a795112957fd9f17be11"
MODULE=legacy.RUST+"/src/ribbon_program.rs"
ANCHOR='    let mut shader = steady.replace(ENTRY, &format!("{RIBBON_ENTRY}{keep}"));'
# Same six-iteration expression as the archived confirmed slower shader.
# Only Neon Tube (the unique f88 material ID 1) gets this additional work.
REPLACEMENT='''    let fault = if key.material == 1 {
        "    var waste=0.0;for(var i=0u;i<6u;i++){waste+=sin(ribbon.pos.x+waste+f32(i));}if(waste>1e30){discard;}\\n"
    } else { "" };
    let mut shader = steady.replace(ENTRY, &format!("{RIBBON_ENTRY}{keep}{fault}"));'''


def inject_shader(source):
    if source.count(ANCHOR)!=1 or "let fault =" in source:
        raise ValueError("exact reviewed shader mutation anchor missing or duplicated")
    return source.replace(ANCHOR,REPLACEMENT,1)


def make_fault(repo,out):
    base=legacy.git(repo,"rev-parse",SOURCE+"^{commit}")
    if base!=SOURCE: raise ValueError("wrong synthetic control base")
    source=legacy.command(["git","show",f"{base}:{MODULE}"],repo,capture_output=True).stdout
    gpu=legacy.git(repo,"show",f"{base}:{legacy.RUST}/src/gpu.rs")
    if gpu.count("Self::NeonTube => 1.,")!=1:
        raise ValueError("unexpected Neon Tube material mapping")
    new=inject_shader(source)
    with tempfile.TemporaryDirectory(prefix="gate-v2-mutation-") as directory:
        tree=Path(directory)/"tree"
        legacy.git(repo,"worktree","add","--detach",str(tree),base)
        try:
            path=tree/MODULE
            if path.read_text()!=source: raise ValueError("control source mismatch")
            path.write_text(new)
            legacy.git(tree,"add","--",MODULE)
            legacy.git(tree,"-c","user.name=Gate v2 synthetic control","-c","user.email=synthetic@example.invalid",
                       "commit","--no-gpg-sign","-m","test-only mutation: slow Neon Tube fragment shader")
            mutant=legacy.git(tree,"rev-parse","HEAD")
            if legacy.git(repo,"diff","--name-only",base,mutant)!=MODULE:
                raise ValueError("unexpected changes in mutant")
        finally:
            legacy.git(repo,"worktree","remove","--force",str(tree))
    materials=material_inventory(gpu)
    focus=["gold","neon-tube","teal","garland"]
    if not set(focus)<=materials: raise ValueError("missing fault control materials")
    ordered=focus+sorted(materials-set(focus))
    # Explicit qualification-only manifest for the pin-pinned same material
    # pair. This file is not approved production policy and is not committed.
    manifest={"schema":1,"cases":[{"id":"material-"+x,"material":x,
                    "state":"compare_target",**FIXED} for x in ordered]}
    out.mkdir(parents=True,exist_ok=True)
    (out/"qualification-manifest.json").write_text(json.dumps(manifest,indent=2))
    (out/"mutation.json").write_text(json.dumps({"base":base,"head":mutant,
        "changed_file":MODULE,"old_sha256":hashlib.sha256(source.encode()).hexdigest(),
        "new_sha256":hashlib.sha256(new.encode()).hexdigest(),"anchor":ANCHOR,
        "replacement":REPLACEMENT,"expected_failure_case":"material-neon-tube"},indent=2))
    print(mutant)


def check_fault(receipt):
    if receipt.get("status")!="COMPLETE_SUBSET" or receipt.get("subset_status")!="FAIL" or receipt.get("group")!="materials":
        raise ValueError("negative control did not reach a real measured failure")
    compared=receipt["comparisons"]["materials"]["v2_classification"]["metrics"]
    failed={k for k,v in compared.items() if v=="FAIL"}
    if (not failed or not all(k.startswith("material-neon-tube/") for k in failed) or
        not any(k in failed for k in ("material-neon-tube/gpu_p50_ms","material-neon-tube/gpu_p95_ms"))):
        raise ValueError(f"negative control failed for the wrong reason: {sorted(failed)}")
    return sorted(failed)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out",type=Path,required=True)
    parser.add_argument("--repo",type=Path,default=Path("."))
    parser.add_argument("action",choices=("make","check"))
    args=parser.parse_args()
    if args.action=="make": make_fault(args.repo.resolve(),args.out.resolve())
    else:
        from gate_v2_receipt import verify_receipt
        data=json.loads((args.out/"evidence.json").read_text())
        mutation=json.loads((args.out/"mutation.json").read_text())
        cases=json.loads((args.out/"qualification-manifest.json").read_text())["cases"][:4]
        if mutation["base"]!=SOURCE or verify_receipt(data,SOURCE,mutation["head"],"materials",cases)!="FAIL":
            raise ValueError("raw negative-control evidence did not reproduce the regression")
        print("Expected detected regression:",check_fault(data))

if __name__=="__main__":
    main()
