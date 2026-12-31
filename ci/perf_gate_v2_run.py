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
import subprocess
import tempfile

import perf_gate_v2_driver as legacy
import perf_gate_v2 as policy

ORIGINAL = legacy.COMMON + legacy.EXTREME + legacy.CHRISTMAS
MATERIAL_MANIFEST = "ci/perf_gate_materials.json"
LEAK_CYCLES = 24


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


def approval_target_equivalent(repo,approved,target):
    """An approved exact product revision survives only policy/doc-only commits.

    A manifest cannot embed its own commit hash. Verify the approved commit
    is in the actual target ancestry and all application/build inputs are
    identical. The budget expires as soon as the product changes.
    """
    if not re.fullmatch(r"[a-f0-9]{40}",approved):
        return False
    try:
        if legacy.git(repo,"rev-parse",approved+"^{commit}")!=approved:
            return False
        legacy.git(repo,"merge-base","--is-ancestor",approved,target)
    except Exception:
        return False
    changed=[p for p in legacy.git(repo,"diff","--no-renames","--name-only","-z",approved,target).split("\0") if p]
    # Deliberately conservative: only these non-product paths may differ.
    return all(p.startswith(("ci/",".github/","docs/")) or
               p in ("AGENTS.md","README.md","CONTRIBUTING.md") for p in changed)


ACTIVE_POLICY="ci/perf_gate_v2_active.json"


def approved_product_equivalent(repo,approved,actual):
    if not re.fullmatch(r"[a-f0-9]{40}",approved): return False
    try:
        if legacy.git(repo,"rev-parse",approved+"^{commit}")!=approved: return False
        # A merge may carry gate, docs, or installer-only changes. Every
        # other path is part of the approval fingerprint, even if not Rust.
        changed=[p for p in legacy.git(repo,"diff","--no-renames","--name-only","-z",approved,actual).split("\0") if p]
    except Exception:
        return False
    return all(p.startswith(("ci/",".github/","docs/","packaging/")) or
               p in ("AGENTS.md","README.md","CONTRIBUTING.md") for p in changed)


def active_manifest(repo,base,head,inventories):
    """Use only target-owned policy. Admission is bound to the exact approved
    product inputs. Once a new material is present in the accepted target it
    automatically becomes a regular unchanged control, not a forever budget."""
    raw=legacy.git(repo,"show",f"{base}:{MATERIAL_MANIFEST}")
    manifest=json.loads(raw)
    config=json.loads(legacy.git(repo,"show",f"{base}:{ACTIVE_POLICY}"))
    if set(config)!={"schema","material_admission","temporal_policy"} or config["schema"]!=1:
        raise ValueError("unapproved active policy version")
    if config["temporal_policy"]!="diagnostic_pending_175":
        raise ValueError("unknown or unreviewed temporal policy")
    admission=config["material_admission"]
    if set(admission)!={"approved_product","new_materials"} or not re.fullmatch(r"[a-f0-9]{40}",admission["approved_product"]):
        raise ValueError("invalid material admission approval")
    admitted=set(admission["new_materials"])
    if len(admitted)!=len(admission["new_materials"]) or not all(policy.SLUG.fullmatch(x) for x in admitted):
        raise ValueError("invalid material admission list")
    reference={c["material"] for c in manifest["cases"] if c["state"] in ("compare_reference","compare_approved")}
    if reference!=admitted:
        raise ValueError("candidate reference list differs from approved admission")
    already=admitted & inventories[base]
    if already and already!=admitted:
        raise ValueError("partial material admission requires a new owner decision")
    if already:
        # All are in the protected target now. Stop comparing to Gold; their
        # previous costs have been accepted and they are ordinary controls.
        for c in manifest["cases"]:
            if c["material"] in admitted:
                c["state"]="compare_target"
                for name in ("approved_target","reference","limits","reference_revision"): c.pop(name,None)
    elif admitted and not approved_product_equivalent(repo,admission["approved_product"],head):
        raise ValueError("approved new-material budget does not cover this product revision")
    for c in manifest["cases"]:
        if c["state"]=="compare_approved" and c["reference_revision"]!=admission["approved_product"]:
            raise ValueError("case reference differs from owner-approved product")
    cases=policy.validate_manifest(manifest,inventories[base],inventories[head],base,
        approved_target_equivalent=lambda prior: approval_target_equivalent(repo,prior,base))
    return raw,cases,config


def write_receipt(out, data):
    (out / "evidence.json").write_text(json.dumps(data, indent=2, allow_nan=False))


def first_image(build, args, root, env, out, label, name):
    with tempfile.TemporaryDirectory(dir=root) as folder:
        path=Path(folder)
        img=path/"first.ppm"
        text, stats=legacy.timed([str(build["app"]), "--profile",str(path/"profile"),
                                  "--capture",str(img),"--capture-frames","1", *args],
                                 build["tree"]/legacy.RUST,env,out/f"{label}-{name}.log")
        adapters=re.findall(r'^Offscreen adapter: AdapterInfo \{ name: "([^"]+)",([^\n]*)\}$',text,re.M)
        if (len(adapters)!=1 or "llvmpipe" not in adapters[0][0].lower() or
                "backend: Vulkan" not in adapters[0][1] or "device_type: Cpu" not in adapters[0][1]):
            raise ValueError(f"{name}: invalid first-image adapter")
        header=b"P6\n1920 1080\n255\n"
        if not img.exists(): raise ValueError("first image missing")
        pixels=img.read_bytes()
        if not pixels.startswith(header) or len(pixels)!=len(header)+1920*1080*3 or not any(pixels[len(header):]):
            raise ValueError(f"{name}: invalid first-image dimensions or blank frame")
        stats["adapter"]=adapters[0][0]
        cache_stats=re.findall(r"^disk shader cache:\s+hits = (\d+), misses = (\d+)$",text,re.M)
        if not cache_stats: raise ValueError(f"{name}: missing Mesa disk cache statistics")
        stats["cache_hits"]=sum(int(h) for h,_ in cache_stats)
        stats["cache_misses"]=sum(int(m) for _,m in cache_stats)
        if label.startswith("absolute-start-") and stats["cache_hits"]==0:
            raise ValueError(f"{name}: warm startup did not hit Mesa disk cache")
        stats["sha256"]=hashlib.sha256(pixels).hexdigest()
        (out/f"{label}-{name}-process.json").write_text(json.dumps(stats))
        print(label, name, json.dumps(stats), flush=True)
        return stats


def series_order(n, start=0):
    # Equal fixed fresh-process counts per variant, ABBA/BAAB balanced.
    if n%2 or n<=0: raise ValueError("invalid fixed series count")
    return [v for i in range(n//2) for v in legacy.block_order(i+start)]


def collect_first(builds, name, args, root, env, out, receipt):
    raw={"base":[], "candidate":[]}
    # Independent caches for each variant and workload. The first capture
    # starts with an empty cache and is reported, not used for the latency
    # cap. All subsequent fresh processes use that same pre-filled cache.
    cold={}
    warm_env={}
    for v in raw:
        cache=Path(tempfile.mkdtemp(prefix=f"startup-{name}-{v}-",dir=root))
        warm_env[v]={**{k:x for k,x in env.items() if not k.startswith("MESA_SHADER_CACHE_") and not k.startswith("MESA_DISK_CACHE_")},
                     "MESA_SHADER_CACHE_DISABLE":"false","MESA_SHADER_CACHE_DIR":str(cache),
                     "MESA_DISK_CACHE_SINGLE_FILE":"false","MESA_DISK_CACHE_DATABASE":"false",
                     "MESA_DISK_CACHE_MULTI_FILE":"true","MESA_SHADER_CACHE_SHOW_STATS":"true"}
        cold[v]=first_image(builds[v],args,root,warm_env[v],out,f"report-cold-start-{v}",name)
        if cold[v]["adapter"]!=receipt["qualification_adapter"]:
            raise ValueError("cold first-image adapter changed")
        # A cache directory or its index alone is not proof of populated
        # multi-file shader data. Require entries before measuring warm starts.
        entries=sum(1 for f in cache.rglob("*") if f.is_file() and
                    re.fullmatch(r"[a-f0-9]{2}",f.parent.name) and
                    re.fullmatch(r"[a-f0-9]{38}",f.name) and f.stat().st_size>0)
        if entries==0: raise ValueError(f"{name}/{v}: Mesa startup cache was not populated")
        cold[v]["cache_entries"]=entries
        print("startup cache prefill",name,v,entries,"entries",flush=True)
        (out/f"report-cold-start-{v}-{name}-process.json").write_text(json.dumps(cold[v]))
    protocol="isolated_prefilled_mesa_cache_v1"
    def add(series, variants):
        order=[v for v in series_order(policy.STARTUP_SAMPLES) if v in variants]
        for i,v in enumerate(order):
            label=f"absolute-start-{series}-{i+1}-{v}"
            observation=first_image(builds[v],args,root,warm_env[v],out,label,name)
            if observation["adapter"]!=receipt["qualification_adapter"]:
                raise ValueError("first-image adapter changed")
            raw[v].append(observation)
            receipt["absolute"]["startup"][name]={"raw":raw,"cold_report":cold,"protocol":protocol,"status":"RUNNING"}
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
        candidate,target=result["candidate"][metric],result["base"][metric]
        candidate["observed_median_delta_percent"]=100*(candidate["median"]/target["median"]-1)
        if candidate["status"]=="FAIL" and target["breaches"]>0:
            candidate["also_in_target"]=True
        if candidate["status"]=="PASS" and candidate["observed_median_delta_percent"]>0:
            candidate["status"]="WARNING"
            candidate["reason"]="positive_observed_growth_within_cap"
    result["raw"]=raw
    result["cold_report"]=cold
    result["protocol"]=protocol
    return result


def compare_group(builds,cases,root,env,out,receipt,name):
    # Keep the actual calibrated two-series comparison, with no first-capture
    # workload mixed into it. The separate absolute collector supplies G4/G5.
    aa=name+"_calibration_aa"
    receipt["comparisons"][aa]={"cases":cases,"base":builds["base"]["ref"],
                                "candidate":builds["base"]["ref"]}
    calibration=legacy.run_calibration(builds["base"],cases,root,env,out,aa,False,receipt)
    adapters={v["adapter"] for v in calibration.values()}
    if len(adapters)!=1: raise ValueError("inconsistent calibration adapter")
    adapter=next(iter(adapters))
    if receipt.get("qualification_adapter",adapter)!=adapter:
        raise ValueError("adapter differs between required comparisons")
    receipt["qualification_adapter"]=adapter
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


def reference_metrics(record, source_case, case, limits):
    if limits is not None and set(limits)!=policy.BUDGET_METRICS:
        raise ValueError("unapproved reference budget metric")
    metrics={}
    for metric in sorted(policy.BUDGET_METRICS):
        source=source_case+"/"+metric
        if source not in record["metrics"]:
            raise ValueError("reference measurement incomplete")
        raw=policy.positive(record["metrics"][source])
        divisor=policy.positive(limits[metric]) if limits is not None else 1.0
        metrics[case+"/"+metric]=raw/divisor
    return {"adapter":record["adapter"],"metrics":metrics}


def compare_reference(build,case,root,env,out,receipt):
    """Same-run candidate reference, normalized by explicit approved ratios.

    Only normalized metrics are judged using the original paired calibration.
    The input vectors remain intact in the receipt. No new material can be
    assigned a measured-as-acceptable budget by the measurement itself.
    """
    cid,reference,limits=case["id"],case["reference"],case["limits"]
    builds={"base":build,"candidate":build}
    name="reference_"+cid
    record={"case":case,"raw_and_scored":{}}
    receipt["comparisons"][name]=record
    def add(blocks,series,aa=False):
        rows=[]; raw_rows=[]
        for j,variant in enumerate(legacy.block_order(len(blocks))):
            source=reference if aa or variant=="base" else cid
            label=f"{name}-{series}-{len(blocks)+1}-{j+1}-{variant}"
            raw=legacy.measure(builds,variant,[source],root,env,out,label,False)
            scored=reference_metrics(raw,source,cid,limits if not aa and variant=="candidate" else None)
            rows.append({"variant":variant,"result":scored})
            raw_rows.append({"variant":variant,"source_case":source,"record":raw,"scored":scored})
            record["raw_and_scored"].setdefault(series,[])
            record["partial_block"]=raw_rows
            write_receipt(out,receipt)
        record["raw_and_scored"][series].append(raw_rows)
        del record["partial_block"]; blocks.append(rows); write_receipt(out,receipt)
    aa=[]
    for _ in range(legacy.CALIBRATION_BLOCKS): add(aa,"calibration",True)
    calibration=legacy.calibrate_blocks(aa); record["calibration"]=calibration
    first=[]
    for i in range(5):
        add(first,"first")
        summary=legacy.compare_calibrated(first,calibration)
        if i>=1 and not any(v["verdict"]=="repeat_required" for v in summary.values()): break
    if legacy.needs_second_series(summary):
        second=[]
        for _ in range(5): add(second,"second")
        summary=legacy.apply_second_series(summary,legacy.compare_calibrated(second,calibration))
    record["summary_normalized_to_budget"]=summary
    record["v2_classification"]=policy.classify_relative_summary(summary)
    write_receipt(out,receipt)
    legacy.print_summary(name+" (normalized by approved ratio)",summary)
    return record["v2_classification"]


def scene_cap_capture(builds,v,root,env,out,label,adapter,warm):
    r=legacy.measure(builds,v,ORIGINAL,root,env,out,label,False)
    if r["adapter"]!=adapter:
        raise ValueError("scene cap adapter changed")
    log=(out/f"{label}-scene.log").read_text()
    cache_stats=re.findall(r"^disk shader cache:\s+hits = (\d+), misses = (\d+)$",log,re.M)
    if not cache_stats: raise ValueError("missing Mesa scene cache statistics")
    stats=dict(r["scene_process"],cache_hits=sum(int(h) for h,_ in cache_stats),
               cache_misses=sum(int(m) for _,m in cache_stats))
    if warm and stats["cache_hits"]==0: raise ValueError("warm scene did not hit Mesa disk cache")
    (out/f"{label}-scene-process.json").write_text(json.dumps(stats))
    print(label,"scene cache",json.dumps(stats),flush=True)
    return stats


def scene_caps(builds,root,env,out,receipt):
    raw={"base":[], "candidate":[]}
    # Original ten-case process, without the additional steady-timing
    # rehearsal. Separate cold capture populates only this variant's cache.
    cap_env={k:v for k,v in env.items() if k not in ("PERF_GATE_WARM_CPU","PERF_GATE_REQUIRE_PREWARM")}
    cold={}; warm_env={}
    protocol="original_8_plus_48_no_rehearsal_prefilled_cache_v1"
    for v in raw:
        cache=Path(tempfile.mkdtemp(prefix=f"scene-cap-{v}-",dir=root))
        warm_env[v]={**{k:x for k,x in cap_env.items() if not k.startswith("MESA_SHADER_CACHE_") and not k.startswith("MESA_DISK_CACHE_")},
                     "MESA_SHADER_CACHE_DISABLE":"false","MESA_SHADER_CACHE_DIR":str(cache),
                     "MESA_DISK_CACHE_SINGLE_FILE":"false","MESA_DISK_CACHE_DATABASE":"false",
                     "MESA_DISK_CACHE_MULTI_FILE":"true","MESA_SHADER_CACHE_SHOW_STATS":"true"}
        label=f"report-cold-scene-{v}"
        cold[v]=scene_cap_capture(builds,v,root,warm_env[v],out,label,receipt["qualification_adapter"],False)
        entries=sum(1 for f in cache.rglob("*") if f.is_file() and
                    re.fullmatch(r"[a-f0-9]{2}",f.parent.name) and
                    re.fullmatch(r"[a-f0-9]{38}",f.name) and f.stat().st_size>0)
        if entries==0: raise ValueError(f"{v}: Mesa scene cache was not populated")
        cold[v]["cache_entries"]=entries
        print("scene cache prefill",v,entries,"entries",flush=True)
        (out/f"{label}-scene-process.json").write_text(json.dumps(cold[v]))
    def add(series, variants):
        order=[v for v in series_order(policy.SCENE_SAMPLES) if v in variants]
        for i,v in enumerate(order):
            label=f"absolute-scene-{series}-{i+1}-{v}"
            raw[v].append(scene_cap_capture(builds,v,root,warm_env[v],out,label,receipt["qualification_adapter"],True))
            receipt["absolute"]["scene"]={"raw":raw,"cold_report":cold,"protocol":protocol,"status":"RUNNING"}
            write_receipt(out,receipt)
    add(1,set(raw))
    triggered={v for v in raw if policy.scene_needs_confirmation([r["rss_kib"] for r in raw[v]])}
    if triggered: add(2,triggered)
    result={}
    for v in raw:
        values=[r["rss_kib"] for r in raw[v]]
        result[v]=policy.absolute_scene(values[:policy.SCENE_SAMPLES],
                                         values[policy.SCENE_SAMPLES:] if v in triggered else None)
    candidate,target=result["candidate"],result["base"]
    candidate["observed_median_delta_percent"]=100*(candidate["median"]/target["median"]-1)
    if candidate["status"]=="FAIL" and target["breaches"]>0:
        candidate["also_in_target"]=True
    if candidate["status"]=="PASS" and candidate["observed_median_delta_percent"]>0:
        candidate["status"]="WARNING"
        candidate["reason"]="positive_observed_growth_within_cap"
    result["raw"]=raw
    result["cold_report"]=cold
    result["protocol"]=protocol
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
    material=policy.RECORD_MATERIAL.findall(text)
    if text.count("GATE_MATERIAL")!=1 or material!=[(case,case.removeprefix("transition-material-"))]:
        raise ValueError("transition material mismatch")
    records=legacy.PROGRAM.findall(text)
    if len(records)!=1 or text.count("GATE_PROGRAM")!=1:
        raise ValueError("missing or duplicate transition program count")
    row,used,total,waits=records[0]
    waits=json.loads(waits)
    if (row!=case or int(total)!=legacy.FRAMES+legacy.WARMUP or
        int(used)!=(legacy.WARMUP+programs.count("specialized") if specialized else 0) or
        not isinstance(waits,list) or (not specialized and waits)):
        raise ValueError("transition program count mismatch")
    for wait in waits: policy.positive(wait)
    raw=legacy.RAW.findall(text)
    if len(raw)!=1 or text.count("GATE_RAW")!=1 or raw[0][0]!=case or json.loads(raw[0][3])!=wall:
        raise ValueError("transition raw frame record mismatch")
    for values in (raw[0][2],raw[0][4]): policy.observations(json.loads(values),legacy.FRAMES)
    return {"wall_ms":wall,"programs":programs,"ready_frame":first,"worst_ms":max(wall),
            "warm_compilation_waits_ms":waits}


def parse_leak(text, count, specialized):
    rows=LEAK.findall(text)
    if text.count("GATE_LEAK")!=LEAK_CYCLES or len(rows)!=LEAK_CYCLES:
        raise ValueError("incomplete leak trace")
    values=[]
    for i,(cycle,rss,cache,used,total,objects) in enumerate(rows,1):
        cycle,rss,cache,used,total=map(int,(cycle,rss,cache,used,total))
        objects=json.loads(objects)
        if (cycle!=i or rss<=0 or cache>8 or total!=count or used!=(count if specialized else 0)
                or not isinstance(objects,list) or len(objects)!=16 or
                any(not isinstance(row,list) or len(row)!=3 or
                    any(type(value)!=int or value<0 for value in row) or
                    row[2]>(1 if index==7 else 0) for index,row in enumerate(objects))):
            raise ValueError("invalid leak observation")
        values.append({"cycle":cycle,"rss_kib":rss,"cache_entries":cache,"objects":objects})
    stable=[(v["cache_entries"],v["objects"]) for v in values[4:]]
    if any(v!=stable[0] for v in stable):
        raise ValueError("live object or bounded cache instability")
    return values


def leak_delta(records):
    if len(records)!=LEAK_CYCLES: raise ValueError("incorrect leak cycle count")
    return min(r["rss_kib"] for r in records[-3:])-max(r["rss_kib"] for r in records[4:7])


def early_spread(two_series):
    if len(two_series)!=2 or any(len(r)!=LEAK_CYCLES for r in two_series):
        raise ValueError("two complete bounded-control series required")
    return max(max(r["rss_kib"] for r in series[4:7])-
               min(r["rss_kib"] for r in series[4:7]) for series in two_series)


def leak_window_deltas(records):
    if len(records)!=LEAK_CYCLES: raise ValueError("incorrect leak cycle count")
    early,mid,late=records[4:7],records[12:15],records[-3:]
    return [min(r["rss_kib"] for r in b)-max(r["rss_kib"] for r in a)
            for a,b in ((early,mid),(mid,late))]


def sustained_leak(records,spread):
    return all(delta>spread for delta in leak_window_deltas(records))


def bounded_spread(two_series):
    spread=early_spread(two_series)
    if all(sustained_leak(series,spread) for series in two_series):
        raise ValueError("both reference processes exhibit sustained growth")
    # The smaller of the two inter-window gaps is six cycles; a 1 MiB/cycle
    # mutation has a 6144 KiB signal in that gap. Never declare a sensitive
    # measurement if the independently calibrated spread reaches it.
    if spread >= 6*1024:
        raise ValueError("RSS leak sensitivity not measurable on this runner")
    return spread


def leak_verdict(two_series,spread):
    if type(spread)!=int or spread<0 or len(two_series)!=2:
        raise ValueError("leak rule not calibrated")
    violations=[sustained_leak(s,spread) for s in two_series]
    # One allocator step does not establish unbounded growth, but must be
    # reported if it exceeds the independently observed spread.
    return "FAIL" if all(violations) else "WARNING" if any(leak_delta(s)>spread for s in two_series) else "PASS"


def transition_verdict(two_traces,steady_p50,limits):
    if len(two_traces)!=2 or len(steady_p50)!=2 or set(limits)!={"excess_ms","multiple"}:
        raise ValueError("transition rule not qualified")
    excess=policy.positive(limits["excess_ms"])
    multiple=policy.positive(limits["multiple"])
    violations=[]
    for trace,steady in zip(two_traces,steady_p50,strict=True):
        worst=policy.positive(trace["worst_ms"]); steady=policy.positive(steady)
        violations.append(worst-steady>excess and worst>multiple*steady)
    return "FAIL" if all(violations) else "WARNING" if any(violations) else "PASS"


def mode_capture(build, env, out, label, mode, cases, fault=None):
    text,stats=legacy.timed([str(build["scene"])],build["tree"]/legacy.RUST,
                            {**env,"PERF_GATE_CASES":",".join(cases),
                             "PERF_GATE_FRAMES":str(legacy.FRAMES),mode:"1",
                             **({fault:"1"} if fault else {})},out/f"{label}.log")
    expected_fault={"PERF_GATE_FAULT_HITCH":"auto-500ms" if mode=="PERF_GATE_AUTO" else "transition-500ms",
                    "PERF_GATE_FAULT_LEAK":"retained-1MiB-per-cycle"}.get(fault)
    fault_rows=re.findall(r"^GATE_FAULT (\S+)$",text,re.M)
    if fault_rows!=([expected_fault] if expected_fault else []):
        raise ValueError("unexpected or missing injected fault record")
    for line in text.splitlines():
        if line.startswith("GATE_"): print(line,flush=True)
    adapters=legacy.ADAPTER.findall(text)
    inventory=re.findall(r"^GATE_INVENTORY ([a-z0-9,-]+)$",text,re.M)
    if len(adapters)!=1 or "llvmpipe" not in adapters[0].lower():
        raise ValueError("unexpected transition/leak adapter")
    if inventory!=[",".join(sorted(build["materials"]))] or text.count("GATE_INVENTORY")!=1:
        raise ValueError("unexpected transition/leak inventory")
    return text,stats,adapters[0]


def steady_after_ready(trace):
    start=trace["ready_frame"]
    if start is None: start=0
    rest=trace["wall_ms"][start+1:]
    if len(rest)<8:
        raise ValueError("transition did not provide a steady interval")
    return policy.nearest_rank(rest,.5)


def qualify_transitions(build,env,out,receipt):
    # This is the reviewer proposal, not an already activated threshold.
    limits={"excess_ms":100,"multiple":10}
    switch="transition-material-neon-tube" if "neon-tube" in build["materials"] else "transition-material-teal"
    evidence={"proposed_limits":limits,"case":switch,"good":[],"fault":[]}
    receipt["transition_control"]=evidence
    adapter=None
    for series,fault in (("good",None),("fault","PERF_GATE_FAULT_HITCH")):
        for i in range(2):
            text,stats,a=mode_capture(build,env,out,f"transition-{series}-{i+1}",
                                      "PERF_GATE_TRANSITION",[switch],fault)
            if adapter is not None and adapter!=a: raise ValueError("transition adapter changed")
            adapter=a
            trace=parse_transition(text,switch,build["specialized_ribbon"])
            evidence[series].append({"trace":trace,"steady_p50_ms":steady_after_ready(trace),"process":stats})
            write_receipt(out,receipt)
        evidence[series+"_verdict"]=transition_verdict([r["trace"] for r in evidence[series]],
                                                       [r["steady_p50_ms"] for r in evidence[series]],limits)
        write_receipt(out,receipt)
    if evidence["fault_verdict"]!="FAIL":
        raise ValueError("500 ms transition control was not detected")
    if evidence["good_verdict"]!="PASS":
        raise ValueError("experimental good transition control did not pass; #175")
    return "CONTROL_DETECTED_PROPOSAL_NOT_ACTIVE"


def qualify_leak(build,env,out,receipt):
    ids=["material-"+x for x in sorted(build["materials"])]
    if not build["specialized_ribbon"] or len(ids)<=8:
        raise ValueError("cache control must exercise eviction")
    evidence={"good":[],"fault":[]}
    receipt["leak_control"]=evidence
    adapter=None
    for series,fault in (("good",None),("fault","PERF_GATE_FAULT_LEAK")):
        for i in range(2):
            text,stats,a=mode_capture(build,env,out,f"leak-{series}-{i+1}","PERF_GATE_LEAK",ids,fault)
            if adapter is not None and adapter!=a: raise ValueError("leak adapter changed")
            adapter=a
            trace=parse_leak(text,len(ids),True)
            evidence[series].append({"trace":trace,"process":stats})
            write_receipt(out,receipt)
        traces=[r["trace"] for r in evidence[series]]
        if series=="good":
            # Freeze before the first retained-allocation run.
            evidence["bounded_spread_kib"]=bounded_spread(traces)
        evidence[series+"_verdict"]=leak_verdict(traces,evidence["bounded_spread_kib"])
        write_receipt(out,receipt)
    if evidence["fault_verdict"]!="FAIL":
        raise ValueError("1 MiB/cycle leak control was not detected")
    return ("CONTROL_DETECTED_GOOD_WARNING" if evidence["good_verdict"]=="WARNING"
            else "CONTROL_DETECTED")


AUTO_BEGIN=re.compile(r"^GATE_AUTO_BEGIN rate=30 interval=5 warm_frames=8 width=1920 height=1080 palette=gold warm_ms=(\S+) warm_cpu_ns=(\d+) warm_wait_ms=(\S+)$",re.M)
AUTO_FRAME=re.compile(r"^GATE_AUTO_FRAME (\d+) follow=(orbit|center|chase) transition=([01]) ready=([01]) program=(\S+) wall_ms=(\S+) poll_ms=(\S+) ribbon_poll_ms=(\S+) cpu_ns=(\d+) segments=(\d+) vertices=(\d+) fault=([01]) key=(\d+/[01]/\d+/[01]) path=(packed|indexed|direct)$",re.M)
AUTO_END=re.compile(r"^GATE_AUTO_END frames=(\d+) flights=(\d+) ready_elapsed_ms=(\S+) elapsed_ms=(\S+) fault_injected=([01])$",re.M)


def nonnegative(x):
    import math
    v=float(x)
    if not math.isfinite(v) or v<0: raise ValueError("invalid Auto poll/compile time")
    return v


def parse_auto(text, injected):
    begins=AUTO_BEGIN.findall(text); ends=AUTO_END.findall(text); rows=AUTO_FRAME.findall(text)
    if (len(begins)!=1 or len(ends)!=1 or text.count("GATE_AUTO_BEGIN")!=1 or
        text.count("GATE_AUTO_END")!=1 or text.count("GATE_AUTO_FRAME")!=len(rows)):
        raise ValueError("missing or malformed Auto records")
    warm_ms,warm_cpu,warm_wait=begins[0]
    warm={"wall_ms":policy.positive(float(warm_ms)),"cpu_ns":policy.positive(int(warm_cpu)),
          "wait_ms":nonnegative(warm_wait)}
    count,flights,ready_ms,elapsed_ms,fault=ends[0]
    if int(count)!=len(rows) or not 1<=len(rows)<=1800 or int(flights)!=3 or bool(int(fault))!=injected:
        raise ValueError("incomplete Auto flight cycle or wrong fault marker")
    results=[]; groups=[]; last_ready=False
    for i,(index,follow,active,ready,program,wall,poll,ribbon_poll,cpu,seg,vert,fault,key,path) in enumerate(rows):
        if int(index)!=i: raise ValueError("Auto frame sequence mismatch")
        active=bool(int(active)); ready=bool(int(ready)); fault=bool(int(fault))
        w=policy.positive(float(wall)); p=nonnegative(poll); r=nonnegative(ribbon_poll)
        if w<p+r or (last_ready and not ready):
            raise ValueError("invalid Auto timing/readiness")
        last_ready=ready
        if (active and (program!="transition" or not ready)) or (not active and program not in ("specialized","shared")):
            raise ValueError("wrong Auto program")
        key_parts=key.split("/")
        if key_parts[:3]!=["0","0",str(("orbit","center","chase").index(follow))]:
            raise ValueError("foreign Auto material/camera key")
        if (key_parts[3]!=("0" if path=="direct" else "1") or
            int(vert)!=int(seg)*(4 if path=="indexed" else 6)):
            raise ValueError("Auto effective key contradicts actual geometry path")
        row={"index":i,"follow":follow,"active":active,"ready":ready,"program":program,"wall_ms":w,"key":key,"path":path,
             "poll_ms":p,"ribbon_poll_ms":r,"cpu_ns":policy.positive(int(cpu)),
             "segments":policy.positive(int(seg)),"vertices":policy.positive(int(vert)),"fault":fault}
        if not groups or groups[-1][0]["follow"]!=follow: groups.append([])
        groups[-1].append(row); results.append(row)
    if [g[0]["follow"] for g in groups]!=["orbit","center","chase","orbit"]:
        raise ValueError("wrong Auto flight sequence")
    if len(groups[0])<149 or any(v["active"] or v["program"]!="specialized" for v in groups[0]):
        raise ValueError("initial Auto orbit not stable or flight began early")
    fault_rows=[r for r in results if r["fault"]]
    if len(fault_rows)!=int(injected) or (injected and (not fault_rows[0]["active"] or
       fault_rows[0]["index"]!=groups[1][0]["index"] or fault_rows[0]["wall_ms"]<500)):
        raise ValueError("synthetic hitch missing or in wrong frame")
    details=[]; ready_keys=set()
    for i,group in enumerate(groups):
        active_rows=[r for r in group if r["active"]]
        settled=[r for r in group if not r["active"]]
        if i and (not 44<=len(active_rows)<=46 or group!=active_rows+settled):
            raise ValueError("Auto flight not complete/contiguous")
        if 0<i<3 and not 149<=len(group)<=151:
            raise ValueError("Auto dwell unexpectedly changed")
        if i==3 and len(settled)<8:
            raise ValueError("missing post-flight steady frames")
        programs=[r["program"] for r in settled]
        if "specialized" not in programs:
            raise ValueError("settled mode never specialized")
        # At most six keys (three follow modes × two geometry paths) fit
        # inside the eight-program cache. A previously ready key must not
        # fall back even after another key or follow mode was visited.
        for row in settled:
            if row["program"]=="specialized": ready_keys.add(row["key"])
            elif row["key"] in ready_keys: raise ValueError("settled Auto program reverted for cached key")
        if i==3 and programs[-8:]!=["specialized"]*8:
            raise ValueError("final Orbit never settled")
        first=programs.count("shared")
        steady=policy.nearest_rank([r["wall_ms"] for r in settled if r["program"]=="specialized"],.5)
        reference=max(steady,details[-1]["steady_p50_ms"]) if details else steady
        worst=max(r["wall_ms"] for r in group)
        details.append({"follow":group[0]["follow"],"frames":len(group),"flight_frames":len(active_rows),
                        "shared_frames":first,"steady_p50_ms":steady,"reference_ms":reference,
                        "worst_ms":worst,"excess_ms":worst-reference,"ratio":worst/reference,
                        "worst_flight_ms":max((r["wall_ms"] for r in active_rows),default=None)})
    return {"warm":warm,"frames":results,"phases":details,"pipeline_ready_elapsed_ms":policy.positive(float(ready_ms)),
            "cycle_elapsed_ms":policy.positive(float(elapsed_ms)),
            "pending_cpu_ns":sum(r["cpu_ns"] for r in results if not r["ready"]),
            "poll_ms":sum(r["poll_ms"] for r in results),"ribbon_poll_ms":sum(r["ribbon_poll_ms"] for r in results),
            "fault_injected":injected}


def auto_violations(trace,limits):
    if set(limits)!={"excess_ms","multiple"}: raise ValueError("no verified Auto limits")
    return [p["follow"] for p in trace["phases"]
            if p["excess_ms"]>limits["excess_ms"] and p["ratio"]>limits["multiple"]]


def qualify_auto(build,env,out,receipt):
    limits={"excess_ms":100,"multiple":10}
    evidence={"proposed_limits":limits,"good":[],"fault":[]}
    receipt["auto_control"]=evidence
    adapter=None
    for series,fault in (("good",None),("fault","PERF_GATE_FAULT_HITCH")):
        for i in range(2):
            text,stats,a=mode_capture(build,env,out,f"auto-{series}-{i+1}","PERF_GATE_AUTO",
                                      ["auto-trefoil-fhd"],fault)
            if adapter is not None and adapter!=a: raise ValueError("Auto adapter changed")
            adapter=a
            trace=parse_auto(text,bool(fault))
            evidence[series].append({"trace":trace,"process":stats,"violations":auto_violations(trace,limits)})
            write_receipt(out,receipt)
        bad=[bool(r["violations"]) for r in evidence[series]]
        evidence[series+"_verdict"]="FAIL" if all(bad) else "WARNING" if any(bad) else "PASS"
        write_receipt(out,receipt)
    if evidence["fault_verdict"]!="FAIL":
        raise ValueError("500 ms Auto flight control was not detected")
    if evidence["good_verdict"]!="PASS":
        raise ValueError("experimental good Auto control did not pass; #175")
    return "CONTROL_DETECTED_PROPOSAL_NOT_ACTIVE"



def release_temporal(build,env,out,receipt):
    """Required actual switch/flight structure; #175's absolute hitch proposal
    remains diagnostic until separately accepted. Never hide the timings."""
    if not build["specialized_ribbon"] or "neon-tube" not in build["materials"]:
        raise ValueError("required specialized transition case unavailable")
    limits={"excess_ms":100,"multiple":10}
    evidence={"proposed_limits":limits,"policy":"diagnostic_only_pending_175","switch":[],"auto":[]}
    receipt["temporal_release"]=evidence
    adapter=None
    for i in range(2):
        for kind,mode,cases in (("switch","PERF_GATE_TRANSITION",["transition-material-neon-tube"]),
                                ("auto","PERF_GATE_AUTO",["auto-trefoil-fhd"])):
            text,stats,a=mode_capture(build,env,out,f"release-{kind}-{i+1}",mode,cases)
            if adapter is not None and adapter!=a: raise ValueError("temporal adapter changed")
            adapter=a
            trace=(parse_transition(text,cases[0],True) if kind=="switch" else parse_auto(text,False))
            evidence[kind].append({"trace":trace,"process":stats})
            write_receipt(out,receipt)
    evidence["adapter"]=adapter
    evidence["proposed_switch_verdict"]=transition_verdict([r["trace"] for r in evidence["switch"]],
        [steady_after_ready(r["trace"]) for r in evidence["switch"]],limits)
    violations=[auto_violations(r["trace"],limits) for r in evidence["auto"]]
    evidence["proposed_auto_violations"]=violations
    evidence["proposed_auto_verdict"]="FAIL" if all(violations) else "WARNING" if any(violations) else "PASS"
    write_receipt(out,receipt)
    return "WARNING" if "PASS"!=evidence["proposed_switch_verdict"] or "PASS"!=evidence["proposed_auto_verdict"] else "PASS"


def leak_reference_revision(repo,base,head,inventories,config=None):
    if inventories[base]==inventories[head] and len(inventories[base])>8:
        return base
    if config is None:
        raise ValueError("cache qualification needs a reviewed reference")
    ref=config["material_admission"]["approved_product"]
    if not approved_product_equivalent(repo,ref,head):
        raise ValueError("cache calibration reference does not match approved admission")
    src=legacy.git(repo,"show",f"{ref}:{legacy.RUST}/src/gpu.rs")
    if material_inventory(src)!=inventories[head] or len(inventories[head])<=8:
        raise ValueError("cache calibration inventory differs from candidate")
    return ref


def release_leak(build,reference,env,out,receipt):
    ids=["material-"+x for x in sorted(build["materials"])]
    if not (build["specialized_ribbon"] and reference["specialized_ribbon"]) or len(ids)<=8:
        raise ValueError("required cache eviction workload unavailable")
    if reference["materials"]!=build["materials"]:
        raise ValueError("cache calibration workload differs from candidate")
    evidence={"calibration":[],"series":[],"materials":ids,
              "reference_binary":{k:reference[k] for k in ("ref","app_sha256","scene_sha256","specialized_ribbon")}}
    receipt["leak_release"]=evidence
    adapter=None
    for series,source in (("calibration",reference),("series",build)):
        for i in range(2):
            text,stats,a=mode_capture(source,env,out,f"release-leak-{series}-{i+1}","PERF_GATE_LEAK",ids)
            if adapter is not None and adapter!=a: raise ValueError("leak adapter changed")
            adapter=a
            evidence[series].append({"trace":parse_leak(text,len(ids),True),"process":stats})
            write_receipt(out,receipt)
        if series=="calibration":
            evidence["bounded_spread_kib"]=bounded_spread([r["trace"] for r in evidence[series]])
    traces=[r["trace"] for r in evidence["series"]]
    evidence["adapter"]=adapter
    evidence["verdict"]=leak_verdict(traces,evidence["bounded_spread_kib"])
    write_receipt(out,receipt)
    return evidence["verdict"]


def smoke(builds,root,env,out,receipt):
    results={}
    for v,b in builds.items():
        # Exercise the actual isolated release binary without linking unrelated
        # product test modules (which still run in the product collection).
        try:
            selftest=legacy.command([str(b["scene"])],b["tree"]/legacy.RUST,
                                    env={**env,"PERF_GATE_SELFTEST":"1"},capture_output=True)
        except subprocess.CalledProcessError as exc:
            print(exc.stdout or "",exc.stderr or "",flush=True)
            raise
        if selftest.stderr.count("GATE_SELFTEST 3/3")!=1:
            raise ValueError("isolated harness helper checks incomplete")
        print(selftest.stderr,flush=True)
        stats=legacy.measure(builds,v,["trefoil-orbit-fhd","material-teal"],root,env,out,
                             "smoke-"+v,False)
        switch="transition-material-neon-tube" if "neon-tube" in b["materials"] else "transition-material-teal"
        text,transition_stats,adapter=mode_capture(b,env,out,"smoke-transition-"+v,
                                                   "PERF_GATE_TRANSITION",[switch])
        transition=parse_transition(text,switch,b["specialized_ribbon"])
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
    parser.add_argument("--group",choices=("original","materials","discovery","smoke","transition-control","leak-control","auto-control","temporal-release","leak-release","identity"),required=True)
    parser.add_argument("--shard",type=int,default=0)
    parser.add_argument("--active",action="store_true",help="Target-controlled required measurement subset")
    parser.add_argument("--qualification-manifest",type=Path,
                        help="Explicit proposed manifest for qualification only; never trusted production policy")
    args=parser.parse_args()
    repo,out=args.repo.resolve(),args.out.resolve()
    out.mkdir(parents=True,exist_ok=True)
    base,head=(legacy.git(repo,"rev-parse",r+"^{commit}") for r in (args.base,args.head))
    if args.active:
        if (base!=args.base or head!=args.head or legacy.git(repo,"rev-parse",head+"^1")!=base or
            args.qualification_manifest or args.group not in ("original","materials","temporal-release","leak-release","identity")):
            raise ValueError("active gate needs an exact target/merge and no qualification override")
    if any(set(legacy.capabilities(repo,rev))!=set(ORIGINAL) for rev in (base,head)):
        raise ValueError("frozen original workload not supported")
    gpu_sources={r:legacy.git(repo,"show",f"{r}:{legacy.RUST}/src/gpu.rs") for r in (base,head)}
    legacy.require_specialized_ribbon_kept(gpu_sources[base],gpu_sources[head])
    inventories={r:material_inventory(gpu_sources[r]) for r in (base,head)}
    if args.group=="identity" and (not args.active or not approved_product_equivalent(repo,base,head) or inventories[base]!=inventories[head]):
        raise ValueError("identity shortcut requires unchanged product inputs")
    approved=active_manifest(repo,base,head,inventories) if args.active and args.group!="identity" else None
    fixed=Path(__file__).with_name("perf_gate_v2_harness.rs").read_text()
    affinity=sorted(os.sched_getaffinity(0))[:2]
    if not affinity: raise ValueError("CPU affinity unavailable")
    os.sched_setaffinity(0,set(affinity))
    icd=legacy.discover_lavapipe_icd()
    receipt={"status":"RUNNING","scope":"active_required_subset" if args.active else "qualification_subset_only","group":args.group,
             "target":base,"head":head,"toolchain":legacy.TOOLCHAIN,"affinity":affinity,
             "harness_sha256":hashlib.sha256(fixed.encode()).hexdigest(),
             "driver_sha256":hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
             "cpu_model":next((l.split(":",1)[1].strip() for l in Path("/proc/cpuinfo").read_text().splitlines() if l.startswith("model name")),platform.machine()),
             "runner_image":os.environ.get("ImageOS"),"runner_image_version":os.environ.get("ImageVersion"),
             "mesa_disk_cache":"disabled_except_isolated_prefilled_absolute_caps","inventories":{k:sorted(v) for k,v in inventories.items()},
             "comparisons":{},"absolute":{"startup":{}}}
    write_receipt(out,receipt)
    with tempfile.TemporaryDirectory(prefix="gate-v2-qualification-") as tmp:
        root=Path(tmp).resolve()
        runtime=root/"xdg"; runtime.mkdir(mode=0o700)
        env={**{k:v for k,v in os.environ.items() if not k.startswith("PERF_GATE_")},"CARGO_TARGET_DIR":str(root/"target"),"CARGO_BUILD_JOBS":"2",
             "WGPU_BACKEND":"vulkan","VK_DRIVER_FILES":str(icd),"VK_ICD_FILENAMES":str(icd),
             "LP_NUM_THREADS":str(len(affinity)),"XDG_RUNTIME_DIR":str(runtime),"LC_ALL":"C",
             "MESA_SHADER_CACHE_DISABLE":"true","PERF_GATE_WARM_CPU":"1",
             "MATHSAVER_BUILD_STAMP":"0","PERF_GATE_REQUIRE_PREWARM":"1"}
        byrev={}
        try:
            for r in dict.fromkeys((base,head)):
                byrev[r]=legacy.build(repo,r,root,fixed,env)
                byrev[r]["materials"]=inventories[r]
            builds={"base":byrev[base],"candidate":byrev[head]}
            receipt["binaries"]={v:{k:b[k] for k in ("ref","app_sha256","scene_sha256","specialized_ribbon")} for v,b in builds.items()}
            if args.group=="identity":
                receipt["subset_status"]="NOT_APPLICABLE" if legacy.identical_programs(builds["base"],builds["candidate"]) else "FAIL"
            elif args.group=="smoke":
                receipt["subset_status"]=smoke(builds,root,env,out,receipt)
            elif args.group=="transition-control":
                receipt["subset_status"]=qualify_transitions(builds["candidate"],env,out,receipt)
            elif args.group=="leak-control":
                receipt["subset_status"]=qualify_leak(builds["candidate"],env,out,receipt)
            elif args.group=="auto-control":
                receipt["subset_status"]=qualify_auto(builds["candidate"],env,out,receipt)
            elif args.group=="temporal-release":
                receipt["subset_status"]=release_temporal(builds["candidate"],env,out,receipt)
            elif args.group=="leak-release":
                ref=leak_reference_revision(repo,base,head,inventories,approved[2] if approved else None)
                if ref not in byrev:
                    byrev[ref]=legacy.build(repo,ref,root,fixed,env)
                    byrev[ref]["materials"]=inventories[head]
                receipt["subset_status"]=release_leak(builds["candidate"],byrev[ref],env,out,receipt)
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
                if args.active:
                    manifest_text,cases,_=approved
                else:
                    manifest_text=(args.qualification_manifest.read_text() if args.qualification_manifest
                                   else legacy.git(repo,"show",f"{base}:{MATERIAL_MANIFEST}"))
                    cases=policy.validate_manifest(json.loads(manifest_text),inventories[base],inventories[head],base,
                        approved_target_equivalent=lambda prior: approval_target_equivalent(repo,prior,base))
                receipt["manifest_sha256"]=hashlib.sha256(manifest_text.encode()).hexdigest()
                active=[c for c in cases if c["state"]!="retired"]
                shards=[active[i:i+4] for i in range(0,len(active),4)]
                if not 0<=args.shard<len(shards): raise ValueError("unknown material shard")
                receipt["expected_shards"]=len(shards); receipt["shard"]=args.shard
                selected=shards[args.shard]
                plain=[c["id"] for c in selected if c["state"]=="compare_target"]
                statuses=[]
                if plain:
                    r=compare_group(builds,plain,root,env,out,receipt,"materials")
                    statuses.append(r["status"])
                exact=[c for c in selected if c["state"]=="compare_approved"]
                if exact:
                    refs={c["reference_revision"] for c in exact}
                    if len(refs)!=1: raise ValueError("mixed exact approved material reference revisions")
                    ref=refs.pop()
                    if not approved_product_equivalent(repo,ref,head):
                        raise ValueError("candidate differs from approved material introduction")
                    if ref not in byrev:
                        byrev[ref]=legacy.build(repo,ref,root,fixed,env)
                        byrev[ref]["materials"]=material_inventory(legacy.git(repo,"show",f"{ref}:{legacy.RUST}/src/gpu.rs"))
                    if byrev[ref]["materials"]!=inventories[head]:
                        raise ValueError("approved reference inventory differs")
                    receipt["approved_reference"]={k:byrev[ref][k] for k in ("ref","app_sha256","scene_sha256","specialized_ribbon")}
                    if not legacy.identical_programs(byrev[ref],builds["candidate"]):
                        raise ValueError("admitted product binaries differ from exact approved reference")
                    receipt["approved_reference_cases"]=[c["id"] for c in exact]
                    receipt["approved_reference_status"]="NOT_APPLICABLE"
                    statuses.append("NOT_APPLICABLE")
                for c in selected:
                    if c["state"]=="compare_reference":
                        r=compare_reference(builds["candidate"],c,root,env,out,receipt)
                        statuses.append(r["status"])
                receipt["subset_status"]=policy.status_for(statuses)
            else:
                # Discovery is explicitly unqualified: measure all new materials
                # against a named reference on the same candidate, never grant
                # an automatic budget or emit a release verdict.
                ids=["material-"+x for x in sorted(inventories[head])]
                shards=[ids[i:i+4] for i in range(0,len(ids),4)]
                if args.shard==-1: chosen=range(len(shards))
                elif 0<=args.shard<len(shards): chosen=[args.shard]
                else: raise ValueError("unknown discovery shard")
                receipt["shard"]=args.shard; receipt["expected_shards"]=len(shards)
                receipt["discovery"]={}
                for j in chosen:
                    selected=list(dict.fromkeys(["material-gold",*shards[j]]))
                    records=[]
                    for i in range(4):
                        records.append(legacy.measure(builds,"candidate",selected,root,env,out,
                                                       f"discovery-{j+1}-{i+1}",False))
                    receipt["discovery"][str(j)]=records
                    write_receipt(out,receipt)
                receipt["subset_status"]="UNQUALIFIED_DISCOVERY"
            receipt["status"]="COMPLETE_SUBSET"
        except Exception as exc:
            receipt["status"]="INCOMPLETE"; receipt["error"]=str(exc)
            raise
        finally:
            write_receipt(out,receipt)
            for r in byrev:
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
