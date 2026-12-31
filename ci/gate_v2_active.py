"""Target-controlled required check planner and independent receipt replay.

The production workflow must use this file and the manifest from the exact
protected target. A qualification/discovery/negative-control receipt cannot
substitute for any required measured subset.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re

import gate_v2_receipt as replay
import loop_qualification as loop
import perf_gate_v2_driver as legacy
import perf_gate_v2 as policy
import perf_gate_v2_run as run


def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()


def plan(repo,base,head):
    if (not all(re.fullmatch(r"[a-f0-9]{40}",r) for r in (base,head)) or
        any(legacy.git(repo,"rev-parse",r+"^{commit}")!=r for r in (base,head)) or
        legacy.git(repo,"rev-parse",head+"^1")!=base):
        raise ValueError("required gate needs exact target and its merge tree")
    target=Path(__file__).parent
    # Verify that this script and all imported measurement files are actually
    # target-owned. (The workflow also materializes them with git show.)
    files=("gate_v2_active.py","perf_gate.py","perf_gate_v2_driver.py","perf_gate_v2_harness.rs","perf_gate_v2.py",
           "perf_gate_v2_run.py","gate_v2_receipt.py","loop_qualification.py",
           "loop_adapter.py","loop_model.py","loop_harness.rs")
    hashes={}
    for name in files:
        raw=legacy.git(repo,"show",f"{base}:ci/{name}")
        # git() strips trailing whitespace. Use the same normalized text here.
        if raw!=(target/name).read_text().strip():
            raise ValueError("required gate code does not match protected target: "+name)
        hashes[name]=hashlib.sha256((target/name).read_bytes()).hexdigest()
    sources={rev:legacy.git(repo,"show",f"{rev}:{legacy.RUST}/src/gpu.rs") for rev in (base,head)}
    inventories={rev:run.material_inventory(src) for rev,src in sources.items()}
    legacy.require_specialized_ribbon_kept(sources[base],sources[head])
    if inventories[base]==inventories[head] and run.approved_product_equivalent(repo,base,head):
        raw=legacy.git(repo,"show",f"{base}:{run.MATERIAL_MANIFEST}")
        groups=[{"id":"identity","group":"identity","shard":0}]
    else:
        raw,cases,config=run.active_manifest(repo,base,head,inventories)
        selected=[c for c in cases if c["state"]!="retired"]
        groups=[{"id":"original","group":"original","shard":0}]
        for index,start in enumerate(range(0,len(selected),4)):
            groups.append({"id":f"materials-{index}","group":"materials","shard":index,
                           "cases":selected[start:start+4]})
        groups.extend({"id":key,"group":key,"shard":0} for key in ("temporal-release","leak-release","schedule"))
        groups[-2]["reference"]=run.leak_reference_revision(repo,base,head,inventories,config)
    return {"target":base,"head":head,"driver_hashes":hashes,"manifest_sha256":digest(raw),
            "inventories":{r:sorted(v) for r,v in inventories.items()},"groups":groups}


def read_json(path):
    return json.loads(path.read_text())


def verify_temporal(receipt,folder):
    evidence=receipt["temporal_release"]
    if evidence["policy"]!="diagnostic_only_pending_175" or evidence["proposed_limits"]!={"excess_ms":100,"multiple":10}:
        raise ValueError("unapproved temporal diagnostic policy")
    traces={}
    for kind in ("switch","auto"):
        if len(evidence[kind])!=2: raise ValueError("missing temporal series")
        traces[kind]=[]
        for i,row in enumerate(evidence[kind],1):
            text=(folder/f"release-{kind}-{i}.log").read_text()
            check_mode_log(text,receipt,evidence["adapter"])
            trace=(run.parse_transition(text,"transition-material-neon-tube",True) if kind=="switch"
                   else run.parse_auto(text,False))
            if row["trace"]!=trace: raise ValueError("temporal trace differs from raw log")
            traces[kind].append(trace)
    limits=evidence["proposed_limits"]
    switch=run.transition_verdict(traces["switch"],[run.steady_after_ready(t) for t in traces["switch"]],limits)
    violations=[run.auto_violations(t,limits) for t in traces["auto"]]
    auto="FAIL" if all(violations) else "WARNING" if any(violations) else "PASS"
    if (switch!=evidence["proposed_switch_verdict"] or auto!=evidence["proposed_auto_verdict"] or
        violations!=evidence["proposed_auto_violations"]):
        raise ValueError("temporal diagnostic contradicts actual frame timings")
    return "PASS" if switch==auto=="PASS" else "WARNING"


def check_mode_log(text,receipt,adapter):
    if "GATE_FAULT" in text: raise ValueError("injected fault in real release measurement")
    if legacy.ADAPTER.findall(text)!=[adapter] or "llvmpipe" not in adapter.lower():
        raise ValueError("missing or changed software adapter")
    if re.findall(r"^GATE_INVENTORY ([a-z0-9,-]+)$",text,re.M)!=[",".join(receipt["inventories"][receipt["head"]])]:
        raise ValueError("incorrect workload inventory")


def verify_leak(receipt,folder,expected_ref):
    evidence=receipt["leak_release"]
    materials=["material-"+x for x in receipt["inventories"][receipt["head"]]]
    if materials!=evidence["materials"] or len(materials)<=8:
        raise ValueError("missing actual cache-eviction workload")
    reference=evidence["reference_binary"]
    if reference["ref"]!=expected_ref or reference["specialized_ribbon"] is not True:
        raise ValueError("wrong independent leak calibration reference")
    if not all(re.fullmatch(r"[a-f0-9]{64}",reference[k]) for k in ("app_sha256","scene_sha256")):
        raise ValueError("missing leak-calibration binary evidence")
    if expected_ref==receipt["target"] and reference!=receipt["binaries"]["base"]:
        raise ValueError("leak calibration contradicts the target binary")
    traces={}
    for series in ("calibration","series"):
        if len(evidence[series])!=2: raise ValueError("missing independent leak series")
        traces[series]=[]
        for i,row in enumerate(evidence[series],1):
            text=(folder/f"release-leak-{series}-{i}.log").read_text()
            check_mode_log(text,receipt,evidence["adapter"])
            trace=run.parse_leak(text,len(materials),True)
            if trace!=row["trace"]: raise ValueError("leak trace differs from raw log")
            traces[series].append(trace)
    spread=run.bounded_spread(traces["calibration"])
    verdict=run.leak_verdict(traces["series"],spread)
    if spread!=evidence["bounded_spread_kib"] or verdict!=evidence["verdict"]:
        raise ValueError("leak verdict contradicts actual RSS trace")
    return verdict


def verify_loop(plan,folder):
    data=read_json(folder/"loop-evidence.json")
    if (data.get("scope")!="loop_release_required" or data.get("status")!="COMPLETE_RELEASE_CONTROLS"
        or data.get("revision")!=plan["head"] or data.get("mutation")!="none"
        or data.get("harness_sha256")!=plan["driver_hashes"]["loop_harness.rs"]
        or set(data["tests"])!=set(loop.TESTS)):
        raise ValueError("incorrect or incomplete required schedule/input receipt")
    for name,row in data["tests"].items():
        log=(folder/(name+".log")).read_text()
        if row["status"]!="PASS" or loop.check_single(log,row["exit_code"],name,False)!="PASS":
            raise ValueError("required input/schedule test failed")
    return "PASS"


def verify_group(plan,group,folder):
    if group["group"]=="schedule": return verify_loop(plan,folder)
    receipt=read_json(folder/"evidence.json")
    if (receipt.get("scope")!="active_required_subset" or receipt.get("status")!="COMPLETE_SUBSET"
        or receipt.get("target")!=plan["target"] or receipt.get("head")!=plan["head"]
        or receipt.get("group")!=group["group"] or receipt.get("inventories")!=plan["inventories"]
        or receipt.get("driver_sha256")!=plan["driver_hashes"]["perf_gate_v2_run.py"]
        or receipt.get("harness_sha256")!=plan["driver_hashes"]["perf_gate_v2_harness.rs"]
        or receipt.get("toolchain")!=legacy.TOOLCHAIN):
        raise ValueError("wrong identity, driver, workload or incomplete active receipt")
    for v,ref in (("base",plan["target"]),("candidate",plan["head"])):
        binary=receipt["binaries"][v]
        if binary["ref"]!=ref or not all(re.fullmatch(r"[a-f0-9]{64}",binary[k]) for k in ("app_sha256","scene_sha256")):
            raise ValueError("missing exact binary evidence")
    name=group["group"]
    if name=="materials":
        if (receipt.get("manifest_sha256")!=plan["manifest_sha256"] or receipt.get("shard")!=group["shard"]
            or receipt.get("expected_shards")!=sum(g["group"]=="materials" for g in plan["groups"])):
            raise ValueError("wrong target manifest or material shard")
        verdict=replay.verify_receipt(receipt,plan["target"],plan["head"],name,group["cases"],folder)
    elif name=="original": verdict=replay.verify_receipt(receipt,plan["target"],plan["head"],name,folder=folder)
    elif name=="temporal-release": verdict=verify_temporal(receipt,folder)
    elif name=="leak-release": verdict=verify_leak(receipt,folder,group["reference"])
    elif name=="identity":
        verdict="NOT_APPLICABLE" if legacy.identical_programs(receipt["binaries"]["base"],receipt["binaries"]["candidate"]) else "FAIL"
    else: raise ValueError("unknown active group")
    if verdict!=receipt["subset_status"]: raise ValueError("contradictory claimed subset verdict")
    return verdict


def aggregate(plan,folders):
    expected={g["id"] for g in plan["groups"]}
    if len(expected)!=len(plan["groups"]) or expected!=set(folders):
        raise ValueError("missing, duplicate or unrecognized required measurement group")
    results={g["id"]:verify_group(plan,g,folders[g["id"]]) for g in plan["groups"]}
    return {"target":plan["target"],"head":plan["head"],"groups":results,"status":policy.status_for(results.values())}


def receipt_folders(root,attempt):
    if type(attempt)!=int or attempt<1:
        raise ValueError("missing exact workflow attempt")
    prefix="gate-v2-active-"
    suffix=f"-{attempt}"
    entries=list(root.iterdir())
    if not entries or any(not p.is_dir() or not p.name.startswith(prefix) or not p.name.endswith(suffix) for p in entries):
        raise ValueError("unexpected artifact/attempt layout")
    return {p.name[len(prefix):-len(suffix)]:p for p in entries}


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo",type=Path,default=Path("."));p.add_argument("--base",required=True);p.add_argument("--head",required=True)
    p.add_argument("--plan-out",type=Path);p.add_argument("--receipts",type=Path);p.add_argument("--attempt",type=int)
    a=p.parse_args(); expected=plan(a.repo.resolve(),a.base,a.head)
    if a.plan_out:
        a.plan_out.write_text(json.dumps(expected,indent=2)); print(json.dumps({"include":[{k:v for k,v in g.items() if k!="cases"} for g in expected["groups"]]}))
    if a.receipts:
        verdict=aggregate(expected,receipt_folders(a.receipts,a.attempt))
        print(json.dumps(verdict,indent=2))
        if verdict["status"]=="FAIL": raise SystemExit(1)
        if verdict["status"]=="NOT_APPLICABLE": print("Both exact app and scene binaries are byte-identical; no resource comparison applicable.")
        if verdict["status"]=="WARNING": print("::warning title=Resource gate::All required measurements complete; see recorded warnings")

if __name__=="__main__": main()
