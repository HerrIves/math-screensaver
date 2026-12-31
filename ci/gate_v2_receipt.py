"""Recompute v2 measured-subset decisions from raw process records.

This does not certify G1, Auto flight, actual input, or all required jobs.
It rejects incomplete/contradictory receipts and never promotes historical
observations or material discovery to release acceptance.
"""
import json
from pathlib import Path
import argparse
import re

import perf_gate_v2_driver as legacy
import perf_gate_v2 as policy
from perf_gate_v2_run import ORIGINAL, reference_metrics, series_order


def expected_metrics(cases):
    suffixes=("cold_prepare_ms","prepare_p50_ms","prepare_p95_ms",
              "wall_p50_ms","wall_p95_ms","gpu_p50_ms","gpu_p95_ms",
              "submitted_segments","submitted_vertices","warm_cpu_seconds")
    return {f"{c}/{i}" for c in cases for i in suffixes}|{
        "scene_process/cpu_seconds","scene_process/rss_kib","scene_process/wall_seconds"}


def validate_record(record,cases,specialized=None):
    """Recompute the frame metrics and geometry from the recorded raw vectors.

    This is in addition to the worker's parse of the original Rust output.
    A median, geometry counter or process metric cannot disagree with its raw
    record merely because the same invented summary was written twice.
    """
    if set(record["cases"])!=set(cases) or set(record["programs"])!=set(cases):
        raise ValueError("incomplete raw scene/program records")
    if set(record["metrics"])!=expected_metrics(cases):
        raise ValueError("incomplete raw metric set")
    metrics=record["metrics"]
    if not isinstance(record["adapter"],str) or "llvmpipe" not in record["adapter"].lower():
        raise ValueError("unexpected software adapter")
    for case in cases:
        raw=record["cases"][case]; program=record["programs"][case]
        if set(program)!={"specialized","compilation_waits_ms"} or type(program["specialized"]) is not bool:
            raise ValueError("invalid program record")
        if specialized is not None and program["specialized"]!=specialized:
            raise ValueError("program record contradicts executable capability")
        waits=program["compilation_waits_ms"]
        if not isinstance(waits,list) or bool(waits)!=program["specialized"]:
            raise ValueError("wrong program compilation evidence")
        for wait in waits: policy.positive(wait)
        derived={"cold_prepare_ms":policy.positive(raw["cold"])}
        for kind in ("prepare","wall","gpu"):
            vector=policy.observations(raw[kind],legacy.FRAMES)
            for q in (.5,.95):
                derived[f"{kind}_p{int(q*100)}_ms"]=policy.nearest_rank(vector,q)
        for kind in ("submitted_segments","submitted_vertices","total_segments"):
            if type(raw[kind]) is not int or raw[kind]<=0:
                raise ValueError("invalid deterministic geometry")
        if raw["submitted_segments"]>raw["total_segments"]:
            raise ValueError("impossible geometry")
        derived.update({kind:raw[kind] for kind in ("submitted_segments","submitted_vertices")})
        if any(metrics[f"{case}/{key}"]!=value for key,value in derived.items()):
            raise ValueError("metric contradicts raw frame vector")
        policy.positive(metrics[f"{case}/warm_cpu_seconds"])
    for key in ("cpu_seconds","rss_kib","wall_seconds"):
        if metrics["scene_process/"+key]!=policy.positive(record["scene_process"][key]):
            raise ValueError("process metric contradicts raw record")


def replay_scene_log(folder,label,record,cases,specialized,inventory):
    if not re.fullmatch(r"[a-z0-9_-]+",label):
        raise ValueError("invalid or unrecognized raw log name")
    text=(folder/f"{label}-scene.log").read_text()
    if "GATE_FAULT" in text:
        raise ValueError("fault in required steady trace")
    actual=legacy.parse_warm_scene(text,cases,specialized,inventory,True)
    stats=json.loads((folder/f"{label}-scene-process.json").read_text())
    for k in ("cpu_seconds","rss_kib","wall_seconds"):
        actual["metrics"]["scene_process/"+k]=policy.positive(stats[k])
    actual["scene_process"]=stats
    actual["first_images"]={}
    if actual!=record:
        raise ValueError("steady measurement contradicts raw log or process receipt")


def validate_blocks(blocks,keys,cases=None,specialized=None,folder=None,name=None,inventories=None):
    if not isinstance(blocks,list) or not blocks:
        raise ValueError("missing raw blocks")
    for i,block in enumerate(blocks):
        if len(block)!=4:
            raise ValueError("incomplete paired block")
        for j,run in enumerate(block):
            if set(run["result"]["metrics"])!=keys:
                raise ValueError("unexpected or incomplete measured metrics")
            if cases is not None:
                validate_record(run["result"],cases,
                    specialized[run["variant"]] if specialized is not None else None)
                if folder is not None:
                    v=run["variant"]
                    expected=f"{name}-{i+1}-{j+1}-{v}"
                    if run["label"]!=expected:
                        raise ValueError("wrong steady run label")
                    replay_scene_log(folder,expected,run["result"],cases,specialized[v],inventories[v])


def replay_pair(receipt,name,folder=None,reference_binary=None):
    comparisons=receipt["comparisons"]
    row=comparisons[name]
    cases=row["cases"]
    if not cases or len(set(cases))!=len(cases):
        raise ValueError("missing or duplicate cases")
    keys=expected_metrics(cases)
    aa=comparisons[row["calibration"]]["runs"]
    first=row["runs"]
    binary={**receipt["binaries"]}
    if reference_binary is not None: binary["base"]=reference_binary
    capability={v:r["specialized_ribbon"] for v,r in binary.items()}
    inventories=None
    if folder is not None:
        inventories={v:receipt["inventories"][receipt["binaries"][v]["ref"]] for v in capability}
        if reference_binary is not None: inventories["base"]=inventories["candidate"]
    validate_blocks(aa,keys,cases,{v:capability["base"] for v in capability},folder,row["calibration"],
                    {v:inventories["base"] for v in capability} if folder is not None else None)
    validate_blocks(first,keys,cases,capability,folder,name,inventories)
    if not 2<=len(first)<=5: raise ValueError("unapproved sample count")
    calibration=legacy.calibrate_blocks(aa)
    summary=legacy.compare_calibrated(first,calibration)
    if any(v["verdict"]=="repeat_required" for v in summary.values()):
        raise ValueError("unfinished relative comparison")
    second_name=name+"_second_series"
    if legacy.needs_second_series(summary):
        second=comparisons[second_name]["runs"]
        if len(second)!=5: raise ValueError("incomplete second series")
        validate_blocks(second,keys,cases,capability,folder,second_name,inventories)
        summary=legacy.apply_second_series(summary,legacy.compare_calibrated(second,calibration))
    elif second_name in comparisons:
        raise ValueError("unscheduled repeat series")
    if row["summary"]!=summary:
        raise ValueError("relative summary contradicts raw observations")
    if name.startswith("materials"):
        summary={("extended_scene/rss_kib" if k=="scene_process/rss_kib" else k):v for k,v in summary.items()}
    result=policy.classify_relative_summary(summary)
    if result!=row["v2_classification"]:
        raise ValueError("claimed v2 verdict contradicts raw observations")
    return result


def replay_reference(row,expected_case,specialized=None,folder=None,inventory=None):
    if row["case"]!=expected_case:
        raise ValueError("reference differs from approved manifest")
    case,reference,limits=(expected_case[k] for k in ("id","reference","limits"))
    raw=row["raw_and_scored"]
    def score(name):
        blocks=[]
        for i,block in enumerate(raw[name]):
            if len(block)!=4 or tuple(x["variant"] for x in block)!=legacy.block_order(i):
                raise ValueError("invalid reference sample order")
            entries=[]
            for j,item in enumerate(block):
                candidate=item["variant"]=="candidate" and name!="calibration"
                source=case if candidate else reference
                if item["source_case"]!=source:
                    raise ValueError("reference case mismatch")
                validate_record(item["record"],[source],specialized)
                if folder is not None:
                    label=f"reference_{case}-{name}-{i+1}-{j+1}-{item['variant']}"
                    replay_scene_log(folder,label,item["record"],[source],specialized,inventory)
                model=reference_metrics(item["record"],source,case,limits if candidate else None)
                if model!=item["scored"]:
                    raise ValueError("reference score not reproducible")
                entries.append({"variant":item["variant"],"result":model})
            blocks.append(entries)
        return blocks
    calibration=legacy.calibrate_blocks(score("calibration"))
    first=score("first")
    if not 2<=len(first)<=5: raise ValueError("invalid reference series length")
    summary=legacy.compare_calibrated(first,calibration)
    if any(v["verdict"]=="repeat_required" for v in summary.values()):
        raise ValueError("unfinished reference measurement")
    if legacy.needs_second_series(summary):
        second=score("second")
        if len(second)!=5: raise ValueError("incomplete reference confirmation")
        summary=legacy.apply_second_series(summary,legacy.compare_calibrated(second,calibration))
    elif "second" in raw: raise ValueError("unrequested reference recalibration")
    if row["summary_normalized_to_budget"]!=summary:
        raise ValueError("reference summary contradicts raw observations")
    result=policy.classify_relative_summary(summary)
    if result!=row["v2_classification"]: raise ValueError("reference verdict inconsistent")
    return result


def observed_growth(candidate,target):
    # Report relative drift within absolute cap; never turn it into a hard failure.
    if candidate["status"]=="PASS" and candidate["median"]>target["median"]:
        return "WARNING"
    return candidate["status"]


def replay_absolute_startup(receipt,folder=None):
    absolute=receipt["absolute"]
    if set(absolute["startup"])!=set(legacy.FIRST):
        raise ValueError("missing required startup workload")
    statuses=[]
    for name,row in absolute["startup"].items():
        if row.get("protocol")!="isolated_prefilled_mesa_cache_v1":
            raise ValueError("wrong startup cache protocol")
        result={}
        cold=row["cold_report"]
        if set(cold)!={"base","candidate"}:
            raise ValueError("missing cold startup diagnostic")
        def check_capture(record):
            if record["adapter"]!=receipt["qualification_adapter"]:
                raise ValueError("startup adapter mismatch")
            if not isinstance(record["sha256"],str) or not re.fullmatch(r"[a-f0-9]{64}",record["sha256"]):
                raise ValueError("invalid startup image evidence")
            for key in ("wall_seconds","rss_kib","cpu_seconds","time_reported_seconds"):
                policy.positive(record[key])
            for key in ("cache_hits","cache_misses"):
                if type(record[key]) is not int or record[key]<0:
                    raise ValueError("invalid Mesa startup cache statistics")
        def check_file(label,record):
            if folder is None: return
            stats=json.loads((folder/f"{label}-process.json").read_text())
            log=(folder/f"{label}.log").read_text()
            matches=re.findall(r'^Offscreen adapter: AdapterInfo \{ name: "([^"]+)",([^\n]*)\}$',log,re.M)
            if len(matches)!=1 or matches[0][0]!=stats["adapter"] or "backend: Vulkan" not in matches[0][1] or "device_type: Cpu" not in matches[0][1]:
                raise ValueError("startup raw adapter mismatch")
            cache_stats=re.findall(r"^disk shader cache:\s+hits = (\d+), misses = (\d+)$",log,re.M)
            if (not cache_stats or sum(int(h) for h,_ in cache_stats)!=stats["cache_hits"] or
                    sum(int(m) for _,m in cache_stats)!=stats["cache_misses"]):
                raise ValueError("startup cache statistics differ from raw Mesa log")
            if stats!=record:
                raise ValueError("startup process receipt differs from per-run evidence")
        for variant in ("base","candidate"):
            check_capture(cold[variant])
            if type(cold[variant]["cache_entries"]) is not int or cold[variant]["cache_entries"]<=0:
                raise ValueError("prefill did not populate startup cache")
            check_file(f"report-cold-start-{variant}-{name}",cold[variant])
            raw=row["raw"][variant]
            n=policy.STARTUP_SAMPLES
            if len(raw) not in (n,2*n):
                raise ValueError("wrong number of startup captures")
            a=raw[:n]; b=raw[n:] or None
            for record in raw:
                check_capture(record)
                if record["cache_hits"]<=0:
                    raise ValueError("warm startup did not hit Mesa disk cache")
            result[variant]=policy.absolute_startup([r["wall_seconds"] for r in a],
                [r["rss_kib"] for r in a],[r["wall_seconds"] for r in b] if b else None,
                [r["rss_kib"] for r in b] if b else None)
        if folder is not None:
            for series,variants in ((1,{"base","candidate"}),(2,{v for v in ("base","candidate") if len(row["raw"][v])==2*n})):
                indexes={v:0 if series==1 else n for v in variants}
                for i,v in enumerate(x for x in series_order(n) if x in variants):
                    label=f"absolute-start-{series}-{i+1}-{v}-{name}"
                    check_file(label,row["raw"][v][indexes[v]])
                    indexes[v]+=1
        for k in ("latency","rss"):
            verdict=observed_growth(result["candidate"][k],result["base"][k])
            if verdict!=row["candidate"][k]["status"]:
                raise ValueError("startup decision contradicts actual values")
            statuses.append(verdict)
    return statuses


def replay_scene_cap(receipt,folder=None):
    row=receipt["absolute"]["scene"]
    results={}
    if row.get("protocol")!="original_8_plus_48_no_rehearsal_prefilled_cache_v1":
        raise ValueError("wrong original scene RSS protocol")
    cold=row["cold_report"]
    if set(cold)!={"base","candidate"}:
        raise ValueError("missing cold scene diagnostic")
    def check_sample(stats,warm):
        for k in ("rss_kib","cpu_seconds","wall_seconds","time_reported_seconds"):
            policy.positive(stats[k])
        for k in ("cache_hits","cache_misses"):
            if type(stats[k]) is not int or stats[k]<0: raise ValueError("invalid scene cache counters")
        if warm and stats["cache_hits"]<=0: raise ValueError("warm scene cache miss")
        if not warm and (type(stats["cache_entries"]) is not int or stats["cache_entries"]<=0):
            raise ValueError("prefill did not populate scene cache")
    def check_file(label,variant,expected):
        if folder is None: return
        stats=json.loads((folder/f"{label}-scene-process.json").read_text())
        log=(folder/f"{label}-scene.log").read_text()
        if "GATE_PREWARM" in log or "GATE_CPU" in log or "GATE_FAULT" in log:
            raise ValueError("extra workload in frozen scene RSS process")
        record=legacy.parse_scene(log,ORIGINAL,specialized=receipt["binaries"][variant]["specialized_ribbon"])
        cache_stats=re.findall(r"^disk shader cache:\s+hits = (\d+), misses = (\d+)$",log,re.M)
        if (not cache_stats or sum(int(h) for h,_ in cache_stats)!=stats["cache_hits"] or
                sum(int(m) for _,m in cache_stats)!=stats["cache_misses"]):
            raise ValueError("scene cache statistics differ from raw Mesa log")
        if record["adapter"]!=receipt["qualification_adapter"] or stats!=expected:
            raise ValueError("scene RSS differs from per-process evidence")
    for variant in ("base","candidate"):
        check_sample(cold[variant],False)
        check_file(f"report-cold-scene-{variant}",variant,cold[variant])
        raw=row["raw"][variant]; n=policy.SCENE_SAMPLES
        if len(raw) not in (n,n*2): raise ValueError("wrong scene-cap sample count")
        for sample in raw: check_sample(sample,True)
        values=[r["rss_kib"] for r in raw]
        results[variant]=policy.absolute_scene(values[:n],values[n:] or None)
    if folder is not None:
        for series,variants in ((1,{"base","candidate"}),(2,{v for v in ("base","candidate") if len(row["raw"][v])==2*n})):
            indexes={v:0 if series==1 else n for v in variants}
            for i,v in enumerate(x for x in series_order(n) if x in variants):
                label=f"absolute-scene-{series}-{i+1}-{v}"
                check_file(label,v,row["raw"][v][indexes[v]])
                indexes[v]+=1
    verdict=observed_growth(results["candidate"],results["base"])
    # Check every reported policy field against the raw series, not just status.
    # Old receipts retain their original policy and cannot be regraded here.
    for variant,expected in results.items():
        record=row[variant]
        if variant=="candidate":
            expected["status"]=verdict
        if any(k not in record or record[k]!=v for k,v in expected.items()):
            raise ValueError(f"{variant}: scene absolute report contradicts raw observations")
    delta=100*(results["candidate"]["median"]/results["base"]["median"]-1)
    if row["candidate"].get("observed_median_delta_percent")!=delta:
        raise ValueError("scene RSS relative report contradicts raw observations")
    return verdict


def grade_original(receipt,folder=None):
    if receipt["group"]!="original" or receipt["comparisons"]["original"]["cases"]!=ORIGINAL:
        raise ValueError("original workload changed")
    result=replay_pair(receipt,"original",folder)
    return policy.status_for([result["status"],*replay_absolute_startup(receipt,folder),replay_scene_cap(receipt,folder)])


def grade_materials(receipt,expected_cases,folder=None):
    if receipt["group"]!="materials": raise ValueError("unexpected group")
    plain=[c["id"] for c in expected_cases if c["state"]=="compare_target"]
    reference=[c for c in expected_cases if c["state"]=="compare_reference"]
    statuses=[]
    if plain:
        if receipt["comparisons"]["materials"]["cases"]!=plain:
            raise ValueError("wrong material shard")
        statuses.append(replay_pair(receipt,"materials",folder)["status"])
    approved=[c for c in expected_cases if c["state"]=="compare_approved"]
    if approved:
        binary=receipt["approved_reference"]
        refs={c["reference_revision"] for c in approved}
        if (refs!={binary["ref"]} or type(binary["specialized_ribbon"])!=bool or
            not all(re.fullmatch(r"[a-f0-9]{64}",binary[k]) for k in ("app_sha256","scene_sha256"))):
            raise ValueError("wrong exact approved material reference")
        if (receipt["approved_reference_cases"]!=[c["id"] for c in approved] or
            receipt["approved_reference_status"]!="NOT_APPLICABLE" or
            not legacy.identical_programs(binary,receipt["binaries"]["candidate"]) or
            "materials-approved" in receipt["comparisons"]):
            raise ValueError("unapproved or nonidentical same-material admission")
        statuses.append("NOT_APPLICABLE")
    for case in reference:
        statuses.append(replay_reference(receipt["comparisons"]["reference_"+case["id"]],case,receipt["binaries"]["candidate"]["specialized_ribbon"],folder,receipt["inventories"][receipt["head"]] if folder else None)["status"])
    return policy.status_for(statuses)


def verify_receipt(receipt,target,head,expected_group,expected_cases=None,folder=None):
    if (receipt.get("status")!="COMPLETE_SUBSET" or receipt.get("target")!=target
            or receipt.get("head")!=head or receipt.get("group")!=expected_group):
        raise ValueError("wrong identity, incomplete measurement or unexpected group")
    if expected_group=="original":
        verdict=grade_original(receipt,folder)
    elif expected_group=="materials" and expected_cases is not None:
        verdict=grade_materials(receipt,expected_cases,folder)
    else:
        raise ValueError("unqualified/missing workload definition")
    if verdict!=receipt["subset_status"]:
        raise ValueError("subset verdict contradicts raw observations")
    return verdict


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--receipt",type=Path,required=True)
    parser.add_argument("--target",required=True)
    parser.add_argument("--head",required=True)
    parser.add_argument("--group",choices=("original","materials"),required=True)
    parser.add_argument("--cases",type=Path)
    args=parser.parse_args()
    verdict=verify_receipt(json.loads(args.receipt.read_text()),args.target,args.head,args.group,
                           json.loads(args.cases.read_text()) if args.cases else None,args.receipt.parent)
    print("Independently replayed measured subset:",verdict)
    if verdict=="FAIL": raise SystemExit(1)

if __name__=="__main__":
    main()
