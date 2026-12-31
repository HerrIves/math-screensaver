"""Create deterministic, unpublished qualification-only target/merge trees.

The real protected target still selects the old gate. No branch or ref is
changed; only ephemeral commits in the current hosted clone are created.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile

import gate_v2_active as active
import perf_gate_v2_run as driver

RELEASE="f88cc7f5f2d016000332a795112957fd9f17be11"
MANIFEST="ci/fixtures/release-gate-v2/proposed-exact-material-manifest.json"

def create(repo,gate):
    env={**os.environ,"GIT_AUTHOR_NAME":"Gate qualification","GIT_AUTHOR_EMAIL":"qualification@example.invalid",
         "GIT_COMMITTER_NAME":"Gate qualification","GIT_COMMITTER_EMAIL":"qualification@example.invalid",
         "GIT_AUTHOR_DATE":"2026-12-31T00:00:00Z","GIT_COMMITTER_DATE":"2026-12-31T00:00:00Z"}
    def git(*args,data=None,extra=None):
        return subprocess.check_output(["git",*args],cwd=repo,input=data,env={**env,**(extra or {})}).decode().strip()
    if git("rev-parse",gate+"^{commit}")!=gate:
        raise ValueError("qualification needs exact gate head")
    git("cat-file","-e",RELEASE+"^{commit}")
    manifest=json.loads((repo/MANIFEST).read_text())
    admitted=sorted(c["material"] for c in manifest["cases"] if c["state"]=="compare_approved")
    if len(admitted)!=20:
        raise ValueError("unexpected proposed admission")
    config={"schema":1,"material_admission":{"approved_product":RELEASE,"new_materials":admitted},
            "temporal_policy":"diagnostic_pending_175"}
    with tempfile.TemporaryDirectory() as temp:
        idx={"GIT_INDEX_FILE":str(Path(temp)/"index")}
        git("read-tree",gate,extra=idx)
        for name,value in ((driver.MATERIAL_MANIFEST,manifest),(driver.ACTIVE_POLICY,config)):
            blob=git("hash-object","-w","--stdin",data=(json.dumps(value,indent=2)+"\n").encode())
            git("update-index","--add","--cacheinfo",f"100644,{blob},{name}",extra=idx)
        target_tree=git("write-tree",extra=idx)
        base=git("commit-tree",target_tree,"-p",gate,data=b"qualification-only synthetic target\n")
        identity=git("commit-tree",target_tree,"-p",base,"-p",gate,data=b"qualification-only identity merge\n")
        git("read-tree",RELEASE,extra=idx)
        # Overlay the exact gate driver/manifest from the synthetic target,
        # without modifying any product input in the accepted f88 tree.
        entries=subprocess.check_output(["git","ls-tree","-r",base,"ci"],cwd=repo)
        git("update-index","--index-info",data=entries,extra=idx)
        candidate_tree=git("write-tree",extra=idx)
        head=git("commit-tree",candidate_tree,"-p",base,"-p",RELEASE,data=b"qualification-only material admission merge\n")
    if not driver.approved_product_equivalent(repo,RELEASE,head):
        raise ValueError("dry admission product differs from exact f88")
    return {"base":base,"identity":identity,"admission":head}

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--repo",type=Path,default=Path("."));p.add_argument("--gate",required=True)
    p.add_argument("--kind",choices=("identity","admission"))
    p.add_argument("--matrix",action="store_true")
    a=p.parse_args()
    revisions=create(a.repo.resolve(),a.gate)
    if a.matrix:
        groups=[]
        for kind in ("identity","admission"):
            plan=active.plan(a.repo.resolve(),revisions["base"],revisions[kind])
            groups.extend({"kind":kind,**{k:v for k,v in g.items() if k not in ("cases","reference")}} for g in plan["groups"])
        print(json.dumps({"include":groups}))
    else:
        print(json.dumps({"base":revisions["base"],"head":revisions[a.kind]}))

if __name__=="__main__":
    main()
