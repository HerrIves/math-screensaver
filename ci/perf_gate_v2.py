"""Reviewed v2 policy. Pure decisions over validated raw observations.

The original target-controlled gate remains active until this policy and its
measurement entry point pass independent qualification.
"""
import math
import re
import statistics

STARTUP_SAMPLES = 20
SCENE_SAMPLES = 10
STARTUP_P95_SECONDS = 1.0
STARTUP_MEDIAN_TARGET = .5
STARTUP_RSS_KIB = 200 * 1024
SCENE_RSS_KIB = 300 * 1024
SCENE_RSS_HARD_KIB = 320 * 1024
SCENE_RSS_POLICY = "mean300_hard320_v1"
RELATIVE_SUFFIXES = ("/warm_cpu_seconds", "/gpu_p50_ms", "/gpu_p95_ms",
                     "/wall_p50_ms", "/wall_p95_ms")
EXACT_SUFFIXES = ("/submitted_segments", "/submitted_vertices")
DIAGNOSTIC_SUFFIXES = ("/cold_prepare_ms", "/prepare_p50_ms", "/prepare_p95_ms",
                       "/wall_p99_ms", "/gpu_p99_ms")
BUDGET_METRICS = {s[1:] for s in RELATIVE_SUFFIXES + EXACT_SUFFIXES}
SLUG = re.compile(r"[a-z0-9]+(?:-[a-z0-9]+)*")
RECORD_CPU = re.compile(r"^GATE_CPU (\S+) warm_cpu_ns=([1-9][0-9]*)$", re.M)
RECORD_MATERIAL = re.compile(r"^GATE_MATERIAL (\S+) palette=([a-z0-9-]+)$", re.M)


def positive(value):
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        raise ValueError(f"non-numeric sample {value!r}")
    if not math.isfinite(value) or value <= 0:
        raise ValueError(f"invalid sample {value!r}")
    return value


def observations(values, count, integral=False):
    if values is None or len(values) != count:
        raise ValueError(f"expected exactly {count} observations")
    values = [positive(v) for v in values]
    if integral and any(v != int(v) for v in values):
        raise ValueError("RSS/geometry must be integer values")
    return values


def nearest_rank(values, q):
    values = sorted(positive(v) for v in values)
    if not values or not 0 < q <= 1:
        raise ValueError("invalid percentile")
    return values[math.ceil(q * len(values)) - 1]


def cap_report(first, second, cap, status):
    values = first + second
    return {"status":status, "cap":cap, "first":first, "second":second,
            "count":len(values), "maximum":max(values),
            "median":statistics.median(values), "p95":nearest_rank(values,.95),
            "breaches":sum(x > cap for x in values)}


def absolute_startup(seconds, rss, second_seconds=None, second_rss=None):
    a=observations(seconds,STARTUP_SAMPLES)
    r=observations(rss,STARTUP_SAMPLES,True)
    repeat=max(a)>STARTUP_P95_SECONDS or max(r)>STARTUP_RSS_KIB
    if repeat:
        b=observations(second_seconds,STARTUP_SAMPLES)
        s=observations(second_rss,STARTUP_SAMPLES,True)
    else:
        if second_seconds is not None or second_rss is not None:
            raise ValueError("unsolicited startup confirmation")
        b,s=[],[]
    time_breach=any(x>STARTUP_P95_SECONDS for x in a+b)
    latency=("FAIL" if nearest_rank(a+b,.95)>STARTUP_P95_SECONDS else
             "WARNING" if time_breach or statistics.median(a+b)>STARTUP_MEDIAN_TARGET else "PASS")
    rss_status=("FAIL" if max(r)>STARTUP_RSS_KIB and s and max(s)>STARTUP_RSS_KIB else
                "WARNING" if max(r+s)>STARTUP_RSS_KIB else "PASS")
    return {"latency":cap_report(a,b,STARTUP_P95_SECONDS,latency),
            "rss":cap_report(r,s,STARTUP_RSS_KIB,rss_status)}


def scene_needs_confirmation(rss):
    values=observations(rss,SCENE_SAMPLES,True)
    # A hard breach is final; never collect extra samples to dilute it.
    return (max(values)<=SCENE_RSS_HARD_KIB and
            sum(values)>SCENE_RSS_KIB*SCENE_SAMPLES)


def absolute_scene(rss, second=None):
    a=observations(rss,SCENE_SAMPLES,True)
    if scene_needs_confirmation(a):
        b=observations(second,SCENE_SAMPLES,True)
    else:
        if second is not None:
            raise ValueError("unsolicited RSS confirmation")
        b=[]
    hard_breaches=sum(x>SCENE_RSS_HARD_KIB for x in a+b)
    repeated_mean_breach=bool(b) and sum(b)>SCENE_RSS_KIB*SCENE_SAMPLES
    status=("FAIL" if hard_breaches or repeated_mean_breach else
            "WARNING" if max(a+b)>SCENE_RSS_KIB else "PASS")
    report=cap_report(a,b,SCENE_RSS_KIB,status)
    report.update(rss_policy=SCENE_RSS_POLICY,hard_cap=SCENE_RSS_HARD_KIB,
                  hard_breaches=hard_breaches,mean=statistics.mean(a+b),
                  first_mean=statistics.mean(a),
                  second_mean=statistics.mean(b) if b else None)
    return report


def metric_class(metric):
    if metric.endswith(EXACT_SUFFIXES):
        return "exact"
    if metric.endswith(RELATIVE_SUFFIXES):
        return "relative"
    if metric=="scene_process/rss_kib" or re.fullmatch(r"first/[^/]+/(wall_seconds|rss_kib)",metric):
        return "absolute"
    if (metric.endswith(DIAGNOSTIC_SUFFIXES) or
        re.fullmatch(r"first/[^/]+/cpu_seconds",metric) or
        metric in ("scene_process/cpu_seconds","scene_process/wall_seconds","extended_scene/rss_kib")):
        return "diagnostic"
    raise ValueError(f"unknown metric {metric}")


VALID_VERDICTS = {"confirmed_regression","inconclusive_regression","measurement_unreliable",
                  "not_reproduced","not_increased","not_detectable_with_current_runner",
                  "diagnostic_only","not_confirmed_noise"}
def classify_metric(metric, entry):
    kind=metric_class(metric)
    verdict=entry["verdict"]
    if verdict not in VALID_VERDICTS:
        raise ValueError(f"unfinished or unknown verdict {metric}: {verdict}")
    positive(entry["baseline"]); positive(entry["candidate"])
    if kind in ("relative","exact") and verdict=="confirmed_regression":
        return "FAIL"
    if kind=="exact":
        if verdict!="not_increased" or entry["candidate"]>entry["baseline"]:
            raise ValueError("bad exact metric verdict")
        return "PASS"
    if verdict in ("confirmed_regression","inconclusive_regression","measurement_unreliable","not_reproduced","not_detectable_with_current_runner","not_confirmed_noise"):
        return "WARNING"
    if kind in ("absolute","diagnostic") and entry["candidate"]>entry["baseline"]:
        return "WARNING"
    return "PASS"


def status_for(statuses):
    statuses=list(statuses)
    if not statuses or not set(statuses)<={"PASS","WARNING","FAIL","NOT_APPLICABLE"}:
        raise ValueError("missing or invalid status")
    return ("FAIL" if "FAIL" in statuses else "WARNING" if "WARNING" in statuses else
            "PASS" if "PASS" in statuses else "NOT_APPLICABLE")


def classify_relative_summary(summary):
    if not summary:
        raise ValueError("no summary values")
    values={k:classify_metric(k,v) for k,v in summary.items()}
    return {"status":status_for(values.values()),"metrics":values}


def aggregate_required(expected, actual):
    expected=list(expected)
    if not expected or len(set(expected))!=len(expected):
        raise ValueError("empty or duplicate required jobs")
    return "PASS" if all(actual.get(job)=="success" for job in expected) else "FAIL"


def parse_warm_records(text, expected):
    def records(pattern, token):
        rows=pattern.findall(text)
        if text.count(token)!=len(rows) or len(rows)!=len(expected):
            raise ValueError("missing, malformed or duplicate "+token+" records")
        result=dict(rows)
        if len(result)!=len(rows) or set(result)!=set(expected):
            raise ValueError("unexpected "+token+" case")
        return result
    cpu=records(RECORD_CPU,"GATE_CPU")
    materials=records(RECORD_MATERIAL,"GATE_MATERIAL")
    if materials!=expected:
        raise ValueError("material mismatch")
    result={k:int(v)/1e9 for k,v in cpu.items()}
    for value in result.values(): positive(value)
    return result


FIXED={"shape":"Trefoil","camera":"Orbit","width":1920,"height":1080,
       "zoom":1,"phase":165,"effect":"Comet","frames":48}
def validate_manifest(manifest,target_materials,candidate_materials,target_sha, *, approved_target_equivalent=None):
    if not isinstance(manifest,dict) or set(manifest)!={"schema","cases"} or manifest["schema"]!=1:
        raise ValueError("unknown manifest schema")
    if not re.fullmatch(r"[a-f0-9]{40}",target_sha):
        raise ValueError("invalid exact target")
    def approved(c):
        ref=c.get("approved_target")
        return (isinstance(ref,str) and re.fullmatch(r"[a-f0-9]{40}",ref) and
                (ref==target_sha or (approved_target_equivalent is not None and
                                    approved_target_equivalent(ref))))
    cases=manifest["cases"]
    if not isinstance(cases,list) or not cases:
        raise ValueError("no material cases")
    ids=set(); active=set(); byid={}
    for c in cases:
        if not isinstance(c,dict): raise ValueError("invalid case")
        material=c.get("material")
        if not isinstance(material,str) or not SLUG.fullmatch(material):
            raise ValueError("invalid material")
        cid=c.get("id")
        if cid!="material-"+material or cid in ids:
            raise ValueError("case ID mismatch or duplicate")
        ids.add(cid); byid[cid]=c
        if any(c.get(k)!=v or isinstance(c.get(k),bool) for k,v in FIXED.items()):
            raise ValueError("material workload changed")
        state=c.get("state")
        common={"id","material","state",*FIXED}
        extra={"compare_target":set(),"compare_reference":{"approved_target","reference","limits"},
               "compare_approved":{"approved_target","reference_revision"}, "retired":{"approved_target"}}.get(state)
        if extra is None or set(c)!=common|extra:
            raise ValueError("unexpected material manifest fields")
        if state=="retired":
            if material not in target_materials or material in candidate_materials or not approved(c):
                raise ValueError("retirement not applicable to exact target")
            continue
        if state=="compare_target":
            if material not in target_materials:
                raise ValueError("missing target case or approved reference")
        elif state=="compare_approved":
            if not approved(c) or not re.fullmatch(r"[a-f0-9]{40}",c["reference_revision"]):
                raise ValueError("unapproved exact material reference")
            if material in target_materials:
                raise ValueError("existing material must compare with the target")
        elif state=="compare_reference":
            if not approved(c):
                raise ValueError("missing or expired approval")
            limits=c.get("limits")
            if not isinstance(limits,dict) or set(limits)!=BUDGET_METRICS:
                raise ValueError("missing exact numeric budget")
            for n in limits.values(): positive(n)
        else:
            raise ValueError("unknown manifest case state")
        active.add(material)
    if active!=set(candidate_materials) or not set(target_materials)<=set(c["material"] for c in cases):
        raise ValueError("manifest omits supported material")
    for c in cases:
        if c["state"]=="compare_reference":
            ref=byid.get(c.get("reference"))
            if not ref or ref["state"]!="compare_target" or ref["id"]==c["id"]:
                raise ValueError("missing independent reference")
    return cases
