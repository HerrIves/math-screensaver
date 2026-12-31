"""Hosted qualification of the transplanted *actual* event-loop source.

Expected historical failures are negative controls, never a release pass.
No window is shown; the adapter uses the real event body and app on virtual
time, with a stubbed presentation layer. The product checkout is not edited.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile

import loop_adapter as adapter
import perf_gate as git

MAIN="8a0c76c3fa8c600ba662f7ba648bcf20abbdb6b1"
F88="f88cc7f5f2d016000332a795112957fd9f17be11"
OLD_TRACK="987dbb600deeab0678742b7a4384c248094b0c1e"
FIXED_TRACK="bf095185f4f3e6f2cfead579db6c0634f70ba148"
BAD_STATION="2728d5a78faffa4db93cf17171acadb080ab16af"
TESTS=("schedule_exact_counts","input_track_button_visits_every_mode",
       "input_track_button_keeps_two_clicks_before_one_frame","input_double_click_on_control_does_not_reset",
       "input_double_click_resets_only_inside_time_and_distance","input_double_click_returns_every_mode_to_orbit",
       "input_double_click_cancels_station_restore")
EXPECTED_FAILURES={MAIN:{"input_track_button_keeps_two_clicks_before_one_frame"},
                   F88:set(),OLD_TRACK:{"input_track_button_keeps_two_clicks_before_one_frame"},
                   FIXED_TRACK:set(),BAD_STATION:{"input_double_click_cancels_station_restore"}}


def mutation(tree,mode):
    if mode=="none": return None
    if mode=="rate31":
        path=tree/adapter.RUST/"src/host.rs"
        old="Self::Current | Self::Thirty => Some(30),"
        new="Self::Current => Some(30), Self::Thirty => Some(31),"
    elif mode=="paused-redraw":
        path=tree/adapter.RUST/"src/main.rs"
        old="} else if app.paused {\n"
        new=old+"                    window.request_redraw();\n"
    else: raise ValueError("unapproved synthetic mutation")
    src=path.read_text()
    if src.count(old)!=1: raise ValueError("exact mutation anchor unavailable")
    path.write_text(src.replace(old,new,1))
    return {"file":str(path.relative_to(tree)),"before":old,"after":new}


def check_single(stdout,code,name,expected_failure,mutation_mode="none"):
    # A missing test or compile error cannot stand in for the expected RED.
    if stdout.count("running 1 test")!=1 or "test loop_gate::"+name not in stdout:
        raise ValueError("did not execute the exact expected Rust test")
    verdict="failed" if expected_failure else "ok"
    pattern=(r"test result: "+verdict+r"\. "+
             (r"0 passed; 1 failed;" if expected_failure else r"1 passed; 0 failed;"))
    if not re.search(pattern,stdout,re.I) or (code!=0)!=expected_failure:
        raise ValueError(f"{name}: result differs from the declared control")
    if name=="schedule_exact_counts":
        rows=re.findall(r"GATE_SCHEDULE (\S+) hz=(\d+) frames=(\d+) expected=(\d+)",stdout)
        if not rows or len({(n,h) for n,h,_,_ in rows})!=len(rows):
            raise ValueError("missing or duplicate actual schedule count")
        wrong={n for n,h,actual,expected in rows if actual!=expected}
        if expected_failure:
            if mutation_mode=="rate31" and not any(n.startswith("thirty-") for n in wrong):
                raise ValueError("31 FPS fault failed for the wrong reason")
            if mutation_mode=="paused-redraw" and "paused-idle" not in wrong:
                raise ValueError("paused redraw fault failed for the wrong reason")
        elif wrong:
            raise ValueError("schedule pass contradicts actual counts")
    elif expected_failure:
        signal={"input_track_button_keeps_two_clicks_before_one_frame":"GATE_INPUT coalesced-track-clicks",
                "input_double_click_cancels_station_restore":"GATE_INPUT station-reset"}[name]
        if signal not in stdout or "assertion" not in stdout:
            raise ValueError("negative did not reach its intended predicate")
    elif "GATE_INPUT" not in stdout:
        raise ValueError("missing actual input observation")
    return "EXPECTED_FAIL" if expected_failure else "PASS"


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo",type=Path,default=Path("."))
    parser.add_argument("--out",type=Path,required=True)
    parser.add_argument("--revision",required=True)
    parser.add_argument("--production",action="store_true",help="Required candidate suite; no expected failures or mutations")
    parser.add_argument("--mutation",choices=("none","rate31","paused-redraw"),default="none")
    args=parser.parse_args()
    if args.production:
        if args.mutation!="none" or not re.fullmatch(r"[a-f0-9]{40}",args.revision):
            raise ValueError("production input suite needs an exact unmodified revision")
    elif args.revision not in EXPECTED_FAILURES:
        raise ValueError("unapproved historical control")
    if args.mutation!="none" and args.revision!=F88:
        raise ValueError("synthetic controls use the exact f88 revision")
    repo,out=args.repo.resolve(),args.out.resolve()
    if git.git(repo,"rev-parse",args.revision+"^{commit}")!=args.revision:
        raise ValueError("not an exact local commit")
    out.mkdir(parents=True,exist_ok=True)
    receipt={"status":"RUNNING","scope":"loop_release_required" if args.production else "loop_qualification_not_release","revision":args.revision,
             "mutation":args.mutation,"tests":{}}
    def save(): (out/"loop-evidence.json").write_text(json.dumps(receipt,indent=2))
    save()
    with tempfile.TemporaryDirectory(prefix="gate-v2-loop-") as directory:
        tree=Path(directory)/"tree"
        git.git(repo,"worktree","add","--detach",str(tree),args.revision)
        try:
            receipt["mutation_detail"]=mutation(tree,args.mutation)
            harness=Path(__file__).with_name("loop_harness.rs").read_text()
            if not args.production and args.revision in (OLD_TRACK,FIXED_TRACK):
                # Exact older Auto timing differs from the later f88 control.
                # Preserve observed historical values instead of applying an
                # unrelated newer reference. This path is qualification-only.
                anchor="let auto = if hz == 60 { 3058 } else { 5563 };"
                if harness.count(anchor)!=1:
                    raise ValueError("historical Auto reference anchor missing")
                harness=harness.replace(anchor,"let auto = if hz == 60 { 3116 } else { 5724 };",1)
                receipt["historical_auto_reference"]={"60":3116,"120":5724,
                    "job":163920319921 if args.revision==OLD_TRACK else 163920320552,
                    "run":52944964465,"scope":"pinned historical qualification only"}
            receipt["adapter"]=adapter.install(tree,harness)
            receipt["harness_sha256"]=hashlib.sha256(harness.encode()).hexdigest()
            save()
            names=TESTS if args.mutation=="none" else ("schedule_exact_counts",)
            failures=[]
            for name in names:
                result=subprocess.run(["cargo","+"+git.TOOLCHAIN,"test","--locked","--bin","math-saver-native",
                                       "loop_gate::"+name,"--","--exact","--nocapture","--test-threads=1"],
                                      cwd=tree/adapter.RUST,text=True,stdout=subprocess.PIPE,stderr=subprocess.STDOUT)
                print(result.stdout,flush=True)
                (out/(name+".log")).write_text(result.stdout)
                should_fail=not args.production and (args.mutation!="none" or name in EXPECTED_FAILURES[args.revision])
                test={"exit_code":result.returncode,"scheduled_or_input":[line for line in result.stdout.splitlines()
                       if "GATE_SCHEDULE" in line or "GATE_INPUT" in line]}
                receipt["tests"][name]=test
                save()
                try:
                    test["status"]=check_single(result.stdout,result.returncode,name,should_fail,args.mutation)
                except ValueError as exc:
                    test["status"]="UNEXPECTED"
                    test["error"]=str(exc)
                    failures.append(name)
                    save()
                    if "running 1 test" not in result.stdout:
                        raise ValueError("test compilation/entry failed; cannot qualify") from exc
                save()
            if failures:
                raise ValueError("unexpected control results: "+", ".join(failures))
            receipt["status"]="COMPLETE_RELEASE_CONTROLS" if args.production else "COMPLETE_EXPECTED_CONTROLS"
        except Exception as exc:
            receipt["status"]="INCOMPLETE_OR_UNEXPECTED";receipt["error"]=str(exc)
            raise
        finally:
            save()
            git.git(repo,"worktree","remove","--force",str(tree))

if __name__=="__main__":
    main()
