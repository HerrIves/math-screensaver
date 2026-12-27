#!/usr/bin/env python3
"""Start a single disposable MathSaver worker for an already-approved queued run.
Run on the Windows Docker Desktop host with Python 3 and gh authenticated there.
No repository or organization registration scope is changed.
"""
import argparse
import json
import re
import subprocess

REPO = "HerrIves/math-screensaver"
WORKFLOW = ".github/workflows/rust-resource-local.yml"
RUNNER_IMAGE = "math-screensaver-perf-runner:v1"
PROXY_IMAGE = "math-screensaver-perf-proxy:v1"
LABEL = re.compile(r"math-screensaver-perf-[0-9a-f]{32}")
REQUIRED = {"self-hosted", "linux", "x64", "math-screensaver-performance"}


def cmd(args, **kw):
    return subprocess.run(args, check=True, text=True, **kw)


def gh_json(endpoint):
    path = f"repos/{REPO}" + ("/"+endpoint if endpoint else "")
    return json.loads(cmd(["gh", "api", path],
                          capture_output=True, timeout=30).stdout)


def validate_queued(repo, run, jobs, label):
    if not LABEL.fullmatch(label):
        raise ValueError("Invalid one-job label")
    if repo.get("full_name", "").lower() != REPO.lower() or repo.get("private") is not True:
        raise ValueError("Only the owner's private MathSaver repository may use this worker")
    if (run.get("event") != "workflow_dispatch" or run.get("head_branch") != "main"
            or run.get("path") != WORKFLOW
            or run.get("actor", {}).get("login", "").lower() != "herrives"
            or run.get("triggering_actor", {}).get("login", "").lower() != "herrives"):
        raise ValueError("Not the approved owner-dispatched main workflow")
    matched = [j for j in jobs if j.get("status") == "queued"
               and j.get("name") == "Rust paired resource qualification (local)"
               and REQUIRED | {label} == set(j.get("labels", []))]
    if len(matched) != 1:
        raise ValueError("No unique queued job for this one-job label")
    return matched[0]["id"]


PROBE = r"""
import http.client, os, socket, tempfile
assert os.getuid() == 1001
assert not os.path.exists("/var/run/docker.sock")
with tempfile.TemporaryFile(dir=os.environ["RUNNER_TOOL_CACHE"]) as f:
    f.write(b"ok")
try:
    with socket.create_connection(("1.1.1.1", 443), timeout=3):
        raise AssertionError("direct internet access succeeded")
except OSError:
    pass
def status(target):
    conn = http.client.HTTPConnection("ci-proxy", 8080, timeout=10)
    conn.request("CONNECT", target)
    resp = conn.getresponse()
    ans = resp.status
    conn.close()
    return ans
for blocked in ("evil.example:443","127.0.0.1:443","100.64.0.1:443","host.docker.internal:443"):
    assert status(blocked) == 403
for allowed in ("api.github.com:443","index.crates.io:443","static.crates.io:443"):
    assert status(allowed) == 200
# Narrow probes to known Windows host services and the assigned Docker
# gateway; no LAN scan. Negative probes do NOT replace external enforcement.
for target in filter(None, ("host.docker.internal", os.environ.get("MATHSAVER_DOCKER_GATEWAY"))):
    for port in (135,445):
        try:
            with socket.create_connection((target,port),timeout=3):
                raise AssertionError(f"direct host/gateway service reachable: {port}")
        except OSError:
            pass
assert not any(line.split()[1]=="00000000" for line in open("/proc/net/route")
               if len(line.split()) > 2), "unexpected default IPv4 route"
print("ISOLATION_VERIFIED: unprivileged, no daemon socket, no default route, narrow host/gateway probes blocked, proxy allowlist")
"""


def no_heimdall_work():
    names = cmd(["docker", "ps", "--format", "{{.Names}}"],
                capture_output=True, timeout=20).stdout.splitlines()
    if any(re.match(r"^heimdall-(backend|e2e|performance|ci-runner)-", n) for n in names):
        raise RuntimeError("Heimdall worker active; wait until it finishes. Nothing stopped.")


def start_worker(argv, token):
    # Windows subprocess text mode translates LF to CRLF. Bash read strips
    # only LF, so a CR would become part of the registration token.
    if not token or any(not 33 <= ord(c) <= 126 for c in token):
        raise ValueError("Invalid registration token format")
    subprocess.run(argv, check=True, input=token.encode("ascii") + b"\n", timeout=3900)


def cleanup_runner(name):
    for runner in gh_json("actions/runners?per_page=100").get("runners", []):
        if runner.get("name") == name and not runner.get("busy"):
            cmd(["gh", "api", f"repos/{REPO}/actions/runners/{int(runner['id'])}",
                 "--method", "DELETE"], capture_output=True, timeout=30)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run-id", type=int, required=True)
    parser.add_argument("--label", required=True)
    parser.add_argument("--cpuset", required=True,
                        help="Two dedicated Docker VM logical CPUs, e.g. 2,3")
    parser.add_argument("--exclusive-host", action="store_true", required=True,
                        help="Owner confirms no competing workloads or controllers during test")
    args = parser.parse_args()
    if args.run_id <= 0 or not re.fullmatch(r"[0-9]+,[0-9]+", args.cpuset):
        parser.error("positive run ID and two comma-separated CPUs required")
    if len(set(args.cpuset.split(","))) != 2:
        parser.error("two distinct CPUs required")
    run_path = f"actions/runs/{args.run_id}"
    job = validate_queued(gh_json(""), gh_json(run_path),
                          gh_json(run_path+"/jobs?per_page=100").get("jobs", []), args.label)
    no_heimdall_work()
    suffix = args.label.rsplit("-", 1)[1]
    external = "math-screensaver-egress-" + suffix
    internal = "math-screensaver-internal-" + suffix
    proxy = "math-screensaver-proxy-" + suffix
    names = []
    worker_started = False
    try:
        # Distinct networks/containers; never inspect or modify Heimdall's.
        cmd(["docker", "network", "create", external], capture_output=True, timeout=30)
        names.append(("network", external))
        cmd(["docker", "network", "create", "--internal", internal],
            capture_output=True, timeout=30)
        names.append(("network", internal))
        cmd(["docker", "run", "-d", "--rm", "--name", proxy,
             "--network", external, "--cap-drop=ALL", "--security-opt=no-new-privileges:true",
             "--memory=256m", PROXY_IMAGE], capture_output=True, timeout=30)
        names.append(("rm", proxy))
        cmd(["docker", "network", "connect", "--alias", "ci-proxy", internal, proxy],
            timeout=30)
        # Probe before creating a token. No host files, agent, or socket mounts.
        network = json.loads(cmd(["docker", "network", "inspect", internal],
                                 capture_output=True, timeout=30).stdout)[0]
        if network.get("Internal") is not True or network.get("EnableIPv6") is not False:
            raise RuntimeError("Unexpected internal-network isolation settings")
        gateway = next((c.get("Gateway", "") for c in network["IPAM"]["Config"]
                        if "." in c.get("Gateway", "")), "")
        cmd(["docker", "run", "--rm", "--network", internal, "--cap-drop=ALL",
             "-e", "MATHSAVER_DOCKER_GATEWAY="+gateway,
             "--security-opt=no-new-privileges:true", "--entrypoint", "python3",
             RUNNER_IMAGE, "-c", PROBE], timeout=60)
        no_heimdall_work()
        # Revalidate the exact queue after provisioning.
        if validate_queued(gh_json(""), gh_json(run_path),
                           gh_json(run_path+"/jobs?per_page=100").get("jobs", []),
                           args.label) != job:
            raise RuntimeError("Queued job changed")
        token = cmd(["gh", "api", f"repos/{REPO}/actions/runners/registration-token",
                     "--method", "POST", "--jq", ".token"],
                    capture_output=True, timeout=30).stdout.strip()
        if not token:
            raise RuntimeError("Empty registration token")
        envs = ["RUNNER_NAME="+args.label, "RUNNER_LABEL="+args.label,
                "HTTP_PROXY=http://ci-proxy:8080", "HTTPS_PROXY=http://ci-proxy:8080",
                "http_proxy=http://ci-proxy:8080", "https_proxy=http://ci-proxy:8080",
                "NO_PROXY=127.0.0.1,localhost,::1", "no_proxy=127.0.0.1,localhost,::1"]
        argv = ["docker", "run", "-i", "--rm", "--init", "--name", args.label,
                "--network", internal, "--cap-drop=ALL", "--security-opt=no-new-privileges:true",
                "--cpuset-cpus", args.cpuset, "--memory=8g"]
        for e in envs:
            argv += ["-e", e]
        argv.append(RUNNER_IMAGE)
        worker_started = True
        print(f"Starting one-job worker for run {args.run_id}, job {job}", flush=True)
        start_worker(argv, token)
        token = None
    finally:
        try:
            if worker_started:
                subprocess.run(["docker", "rm", "-f", args.label], capture_output=True, timeout=30)
                cleanup_runner(args.label)
        finally:
            for action, name in reversed(names):
                argv = ["docker", "rm", "-f", name] if action == "rm" else ["docker", "network", "rm", name]
                subprocess.run(argv, capture_output=True, timeout=30)


if __name__ == "__main__":
    main()
