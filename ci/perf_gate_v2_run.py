#!/usr/bin/env python3
"""Qualification runner for v2; never certifies the current protected gate.

Each invocation measures one declared group on a hosted runner. A separate
aggregator must establish completeness before activation; subset success is
explicitly not a release verdict.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import tempfile

import perf_gate as legacy
import perf_gate_v2 as policy

ORIGINAL = legacy.COMMON + legacy.EXTREME + legacy.CHRISTMAS
MATERIAL_MANIFEST = "ci/perf_gate_materials.json"


def material_inventory(source):
    # The reviewed Palette API has a literal ALL and literal label arms.
    # Unknown layouts must get a reviewed adapter, not be guessed from text.
    body = re.search(r"impl Palette \{(.*?)pub fn color\(", source, re.S)
    if not body:
        raise ValueError("unrecognized Palette implementation")
    body = body.group(1)
    all_match = re.search(r"pub const ALL: \[Self; (\d+)\] = \[(.*?)\];", body, re.S)
    if not all_match:
        raise ValueError("unrecognized Palette::ALL")
    names = re.findall(r"Self::([A-Za-z0-9_]+)", all_match[2])
    if len(names) != int(all_match[1]) or len(set(names)) != len(names):
        raise ValueError("invalid Palette::ALL")
    labels = dict(re.findall(r'Self::([A-Za-z0-9_]+)\s*=>\s*"([^"]+)"', body))
    if not set(names) <= set(labels):
        raise ValueError("palette label missing")
    slugs = [labels[n].lower().replace(" ", "-") for n in names]
    if len(set(slugs)) != len(slugs) or not all(policy.SLUG.fullmatch(x) for x in slugs):
        raise ValueError("invalid or duplicate material labels")
    return set(slugs)


def write_receipt(out, data):
    (out / "evidence.json").write_text(json.dumps(data, indent=2, allow_nan=False))


def first_image(build, args, root, env, out, label, name):
    with tempfile.TemporaryDirectory(dir=root) as folder:
        path=Path(folder)
        img=path/"first.ppm"
        text, stats=legacy.timed([str(build["app"]), "--profile",str(path/"profile"),
                                  "--capture",str(img),"--capture-frames","1", *args],
                                 build["tree"]/legacy.RUST,env,out/f"{label}-{name}.log")
        adapters = re.findall(r'llvmpipe[^"\n]*',text,re.I)
        if not adapters or "Vulkan" not in text or not img.exists() or img.stat().st_size<1920*1080*3:
            raise ValueError(f"{name}: invalid first-image evidence")
        stats["sha256"]=hashlib.sha256(img.read_bytes()).hexdigest()
        print(label, name, json.dumps(stats), flush=True)
        return stats


def series_order(n, start=0):
    # Equal fixed fresh-process counts per variant, ABBA/BAAB balanced.
    if n%2 or n<=0: raise ValueError("invalid fixed series count")
    return [v for i in range(n//2) for v in legacy.block_order(i+start)]


def collect_first(builds, name, args, root, env, out, receipt):
    raw={"base":[], "candidate":[]}
    def add(series, variants):
        order=[v for v in series_order(policy.STARTUP_SAMPLES) if v in variants]
        for i,v in enumerate(order):
            label=f"absolute-start-{series}-{i+1}-{v}"
            raw[v].append(first_image(builds[v],args,root,env,out,label,name))
            receipt["absolute"]["startup"][name]={"raw":raw,"status":"RUNNING"}
            write_receipt(out,receipt)
    add(1,set(raw))
    triggered={v for v in raw if any(r["wall_seconds"]>policy.STARTUP_P95_SECONDS or
                                      r["rss_kib"]>policy.STARTUP_RSS_KIB for r in raw[v])}
    if triggered:
        add(2,triggered)
    result={}
    for v in raw:
        a=raw[v][:policy.STARTUP_SAMPLES]
        b=raw[v][policy.STARTUP_SAMPLES:] if v in triggered else None
        result[v]=policy.absolute_startup([r["wall_seconds"] for r in a],
                                         [r["rss_kib"] for r in a],
                                         [r["wall_seconds"] for r in b] if b else None,
                                         [r["rss_kib"] for r in b] if b else None)
    for metric in ("latency","rss"):
        if result["candidate"][metric]["status"]=="FAIL" and result["base"][metric]["status"]=="FAIL":
            result["candidate"][metric]["also_in_target"]=True
    result["raw"]=raw
    return result


def compare_group(builds,cases,root,env,out,receipt,name):
    # Keep the actual calibrated two-series comparison, with no first-capture
    # workload mixed into it. The separate absolute collector supplies G4/G5.
    aa=name+"_calibration_aa"
    receipt["comparisons"][aa]={"cases":cases,"base":builds["base"]["ref"],
                                "candidate":builds["base"]["ref"]}
    calibration=legacy.run_calibration(builds["base"],cases,root,env,out,aa,False,receipt)
    receipt["comparisons"][name]={"cases":cases,"calibration":aa}
    legacy.run_comparison(builds,cases,root,env,out,name,False,receipt,calibration)
    summary=receipt["comparisons"][name]["summary"]
    if name.startswith("materials"):
        # Extended group RSS is diagnostic, not compared to the frozen ten-case cap.
        summary={("extended_scene/rss_kib" if k=="scene_process/rss_kib" else k):v for k,v in summary.items()}
    result=policy.classify_relative_summary(summary)
    receipt["comparisons"][name]["v2_classification"]=result
    write_receipt(out,receipt)
    return result


def scene_caps(builds,root,env,out,receipt):
    raw={"base":[],"candidate":[]}
    def add(series, variants):
        order=[v for v in series_order(policy.SCENE_SAMPLES) if v in variants]
        for i,v in enumerate(order):
            label=f"absolute-scene-{series}-{i+1}-{v}"
            r=legacy.measure(builds,v,ORIGINAL,root,env,out,label,False)
            raw[v].append(r["scene_process"]["rss_kib"])
            receipt["absolute"]["scene"]={"raw":raw,"status":"RUNNING"}
            write_receipt(out,receipt)
    add(1,set(raw))
    triggered={v for v in raw if max(raw[v])>policy.SCENE_RSS_KIB}
    if triggered: add(2,triggered)
    result={}
    for v in raw:
        values=raw[v]
        result[v]=policy.absolute_scene(values[:policy.SCENE_SAMPLES],
                                         values[policy.SCENE_SAMPLES:] if v in triggered else None)
    if result["candidate"]["status"]=="FAIL" and result["base"]["status"]=="FAIL":
        result["candidate"]["also_in_target"]=True
    result["raw"]=raw
    return result


TRANSITION=re.compile(r"^GATE_TRANSITION (\S+) wall=(\[[^\]]*\]) programs=(\[[^\]]*\])$",re.M)
LEAK=re.compile(r"^GATE_LEAK (\d+) rss_kib=(\d+) cache_entries=(\d+) specialized=(\d+)/(\d+) objects=(\[.*\])$",re.M)


def parse_transition(text, case, specialized):
    matches=TRANSITION.findall(text)
    if len(matches)!=1 or text.count("GATE_TRANSITION")!=1 or matches[0][0]!=case:
        raise ValueError("missing or malformed transition result")
    _,wall,programs=matches[0]
    wall=policy.observations(json.loads(wall),legacy.FRAMES)
    programs=json.loads(programs)
    if not isinstance(programs,list) or len(programs)!=legacy.FRAMES:
        raise ValueError("incomplete transition trace")
    first=None
    if specialized:
        if "specialized" not in programs:
            raise ValueError("new material never reached specialization")
        first=programs.index("specialized")
        if programs!=["shared"]*first+["specialized"]*(legacy.FRAMES-first):
            raise ValueError("wrong or reverted transition program")
    elif programs!=["general"]*legacy.FRAMES:
        raise ValueError("unexpected legacy transition program")
    return {"wall_ms":wall,"programs":programs,"ready_frame":first,"worst_ms":max(wall)}


def parse_leak(text, count, specialized):
    rows=LEAK.findall(text)
    if text.count("GATE_LEAK")!=12 or len(rows)!=12:
        raise ValueError("incomplete leak trace")
    values=[]
    for i,(cycle,rss,cache,used,total,objects) in enumerate(rows,1):
        cycle,rss,cache,used,total=map(int,(cycle,rss,cache,used,total))
        objects=json.loads(objects)
        if (cycle!=i or rss<=0 or cache>8 or total!=count or used!=(count if specialized else 0)
                or not isinstance(objects,list) or len(objects)!=16 or
                any(not isinstance(row,list) or len(row)!=2 or
                    any(type(value)!=int or value<0 for value in row) for row in objects)):
            raise ValueError("invalid leak observation")
        values.append({"cycle":cycle,"rss_kib":rss,"cache_entries":cache,"objects":objects})
    stable=[(v["cache_entries"],v["objects"]) for v in values[4:]]
    if any(v!=stable[0] for v in stable):
        raise ValueError("live object or bounded cache instability")
    return values


def leak_delta(records):
    if len(records)!=12: raise ValueError("incorrect leak cycle count")
    return min(r["rss_kib"] for r in records[9:12])-max(r["rss_kib"] for r in records[4:7])


def mode_capture(build, env, out, label, mode, cases):
    text,stats=legacy.timed([str(build["scene"])],build["tree"]/legacy.RUST,
                            {**env,"PERF_GATE_CASES":",".join(cases),
                             "PERF_GATE_FRAMES":str(legacy.FRAMES),mode:"1"},out/f"{label}.log")
    for line in text.splitlines():
        if line.startswith("GATE_"): print(line,flush=True)
    adapters=legacy.ADAPTER.findall(text)
    inventory=re.findall(r"^GATE_INVENTORY ([a-z0-9,-]+)$",text,re.M)
    if len(adapters)!=1 or "llvmpipe" not in adapters[0].lower():
        raise ValueError("unexpected transition/leak adapter")
    if inventory!=[",".join(sorted(build["materials"]))] or text.count("GATE_INVENTORY")!=1:
        raise ValueError("unexpected transition/leak inventory")
    return text,stats,adapters[0]


def smoke(builds,root,env,out,receipt):
    results={}
    for v,b in builds.items():
        # Compile and execute the transplanted harness's own Rust unit tests
        # on the very source tree used for the scene binary.
        test=legacy.command(["cargo","+"+legacy.TOOLCHAIN,"test","--release","--locked",
                             "--bin","math-saver-resource-gate","perf_gate_harness::tests"],
                            b["tree"]/legacy.RUST,env=env,capture_output=True)
        print(test.stdout, test.stderr,flush=True)
        stats=legacy.measure(builds,v,["trefoil-orbit-fhd","material-teal"],root,env,out,
                             "smoke-"+v,False)
        text,transition_stats,adapter=mode_capture(b,env,out,"smoke-transition-"+v,
                                                   "PERF_GATE_TRANSITION",["transition-material-teal"])
        transition=parse_transition(text,"transition-material-teal",b["specialized_ribbon"])
        if adapter!=stats["adapter"]: raise ValueError("adapter changed during smoke")
        material_ids=["material-"+x for x in sorted(b["materials"])]
        text,leak_stats,adapter=mode_capture(b,env,out,"smoke-leak-"+v,"PERF_GATE_LEAK",material_ids)
        if adapter!=stats["adapter"]: raise ValueError("adapter changed during smoke")
        trace=parse_leak(text,len(material_ids),b["specialized_ribbon"])
        results[v]={"warm":stats,"transition":transition,"transition_process":transition_stats,
                    "leak":trace,"leak_process":leak_stats,"leak_delta_kib":leak_delta(trace)}
        receipt["smoke"]=results; write_receipt(out,receipt)
    if results["base"]["warm"]["adapter"]!=results["candidate"]["warm"]["adapter"]:
        raise ValueError("adapter differs between builds")
    # These traces establish compatibility, not a fully calibrated transition
    # or leak predicate. Preserve them for bounded-control qualification.
    return "UNQUALIFIED_SMOKE"


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo",type=Path,default=Path("."))
    parser.add_argument("--base",required=True)
    parser.add_argument("--head",required=True)
    parser.add_argument("--out",type=Path,required=True)
    parser.add_argument("--group",choices=("original","materials","discovery","smoke"),required=True)
    parser.add_argument("--shard",type=int,default=0)
    parser.add_argument("--qualification-manifest",type=Path,
                        help="Explicit proposed manifest for qualification only; never trusted production policy")
    args=parser.parse_args()
    repo,out=args.repo.resolve(),args.out.resolve()
    out.mkdir(parents=True,exist_ok=True)
    base,head=(legacy.git(repo,"rev-parse",r+"^{commit}") for r in (args.base,args.head))
    if any(set(legacy.capabilities(repo,rev))!=set(ORIGINAL) for rev in (base,head)):
        raise ValueError("frozen original workload not supported")
    gpu_sources={r:legacy.git(repo,"show",f"{r}:{legacy.RUST}/src/gpu.rs") for r in (base,head)}
    legacy.require_specialized_ribbon_kept(gpu_sources[base],gpu_sources[head])
    inventories={r:material_inventory(gpu_sources[r]) for r in (base,head)}
    fixed=Path(__file__).with_name("perf_gate_harness.rs").read_text()
    affinity=sorted(os.sched_getaffinity(0))[:2]
    if not affinity: raise ValueError("CPU affinity unavailable")
    os.sched_setaffinity(0,set(affinity))
    icd=legacy.discover_lavapipe_icd()
    receipt={"status":"RUNNING","scope":"qualification_subset_only","group":args.group,
             "target":base,"head":head,"toolchain":legacy.TOOLCHAIN,"affinity":affinity,
             "harness_sha256":hashlib.sha256(fixed.encode()).hexdigest(),
             "driver_sha256":hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
             "cpu_model":next((l.split(":",1)[1].strip() for l in Path("/proc/cpuinfo").read_text().splitlines() if l.startswith("model name")),platform.machine()),
             "runner_image":os.environ.get("ImageOS"),"runner_image_version":os.environ.get("ImageVersion"),
             "mesa_disk_cache":"disabled","inventories":{k:sorted(v) for k,v in inventories.items()},
             "comparisons":{},"absolute":{"startup":{}}}
    write_receipt(out,receipt)
    with tempfile.TemporaryDirectory(prefix="gate-v2-qualification-") as tmp:
        root=Path(tmp).resolve()
        runtime=root/"xdg"; runtime.mkdir(mode=0o700)
        env={**os.environ,"CARGO_TARGET_DIR":str(root/"target"),"CARGO_BUILD_JOBS":"2",
             "WGPU_BACKEND":"vulkan","VK_DRIVER_FILES":str(icd),"VK_ICD_FILENAMES":str(icd),
             "LP_NUM_THREADS":str(len(affinity)),"XDG_RUNTIME_DIR":str(runtime),"LC_ALL":"C",
             "MESA_SHADER_CACHE_DISABLE":"true","PERF_GATE_WARM_CPU":"1"}
        byrev={}
        try:
            for r in dict.fromkeys((base,head)):
                byrev[r]=legacy.build(repo,r,root,fixed,env)
                byrev[r]["materials"]=inventories[r]
            builds={"base":byrev[base],"candidate":byrev[head]}
            receipt["binaries"]={v:{k:b[k] for k in ("ref","app_sha256","scene_sha256","specialized_ribbon")} for v,b in builds.items()}
            if args.group=="smoke":
                receipt["subset_status"]=smoke(builds,root,env,out,receipt)
            elif args.group=="original":
                comparison=compare_group(builds,ORIGINAL,root,env,out,receipt,"original")
                statuses=[comparison["status"]]
                for name, options in legacy.FIRST.items():
                    r=collect_first(builds,name,options,root,env,out,receipt)
                    receipt["absolute"]["startup"][name]=r
                    statuses.extend(r["candidate"][k]["status"] for k in ("latency","rss"))
                    write_receipt(out,receipt)
                r=scene_caps(builds,root,env,out,receipt)
                receipt["absolute"]["scene"]=r; statuses.append(r["candidate"]["status"])
                receipt["subset_status"]=policy.status_for(statuses)
            elif args.group=="materials":
                manifest_text=(args.qualification_manifest.read_text() if args.qualification_manifest
                               else legacy.git(repo,"show",f"{base}:{MATERIAL_MANIFEST}"))
                receipt["manifest_sha256"]=hashlib.sha256(manifest_text.encode()).hexdigest()
                cases=policy.validate_manifest(json.loads(manifest_text),inventories[base],inventories[head],base)
                if any(c["state"]!="compare_target" for c in cases):
                    raise ValueError("reference-budget measurement not yet qualified")
                ids=[c["id"] for c in cases]
                shards=[ids[i:i+4] for i in range(0,len(ids),4)]
                if not 0<=args.shard<len(shards): raise ValueError("unknown material shard")
                receipt["expected_shards"]=len(shards); receipt["shard"]=args.shard
                r=compare_group(builds,shards[args.shard],root,env,out,receipt,"materials")
                receipt["subset_status"]=r["status"]
            else:
                # Discovery is explicitly unqualified: measure all new materials
                # against a named reference on the same candidate, never grant
                # an automatic budget or emit a release verdict.
                ids=["material-"+x for x in sorted(inventories[head])]
                shards=[ids[i:i+4] for i in range(0,len(ids),4)]
                if not 0<=args.shard<len(shards): raise ValueError("unknown discovery shard")
                selected=list(dict.fromkeys(["material-gold",*shards[args.shard]]))
                receipt["shard"]=args.shard; receipt["expected_shards"]=len(shards)
                records=[]
                for i in range(4):
                    records.append(legacy.measure(builds,"candidate",selected,root,env,out,
                                                   f"discovery-{i+1}",False))
                receipt["discovery"]=records
                receipt["subset_status"]="UNQUALIFIED_DISCOVERY"
            receipt["status"]="COMPLETE_SUBSET"
        except Exception as exc:
            receipt["status"]="INCOMPLETE"; receipt["error"]=str(exc)
            raise
        finally:
            write_receipt(out,receipt)
            for r in dict.fromkeys((base,head)):
                tree=root/r[:12]
                if (tree/".git").exists():
                    legacy.git(repo,"worktree","remove","--force",str(tree))
        print(json.dumps({"scope":receipt["scope"],"subset_status":receipt["subset_status"]}),flush=True)
        if receipt["subset_status"]=="WARNING":
            print("::warning title=Gate v2 qualification::Complete measured subset with warnings")
        if receipt["subset_status"]=="FAIL":
            raise SystemExit("Gate v2 qualification subset failed")


if __name__=="__main__":
    main()
