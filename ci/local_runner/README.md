# One-job resource qualification on the Docker Desktop host

This is an opt-in operator route for the private MathSaver repository. It does **not** replace the hosted required resource check, change runner scope, or run ordinary pull-request events on a personal host. The owner must review and explicitly authorize each exact merge tree before dispatch; no fork, public repository, `pull_request_target`, persistent worker, shared worker or host credentials.

## Why a separate runner

Heimdall's existing Docker controller is registered at `HerrIves/Heimdall`, with only `heimdall-backend` and `heimdall-e2e` profiles. Actual Dec 25 [E2E job](https://github.com/HerrIves/Heimdall/actions/runs/51828590418/job/160231892573) and [Backend job](https://github.com/HerrIves/Heimdall/actions/runs/51828590418/job/160231892907) ran on disposable runners. The [performance job](https://github.com/HerrIves/Heimdall/actions/runs/51828590404/job/160231892237) used GitHub-hosted infrastructure. The separate `heimdall-performance` route documented in [Heimdall SELF_HOSTED_CI](https://github.com/HerrIves/Heimdall/blob/main/docs/engineering/SELF_HOSTED_CI.md) is not evidence that a local performance worker is available. These names do not route jobs from MathSaver.

Reuse the physical machine and hardened approach, not the Heimdall registration, proxy, networks or credentials. MathSaver registers only against `HerrIves/math-screensaver` and only for one job. Its image and CONNECT proxy adapt the reviewed Heimdall pinned image/runner and proxy implementation (source proxy blob `aadcc3884f790759dda646eaff9c4929e2eed3dc`); the allowlist is reduced to GitHub and Cargo package endpoints. No Docker socket, host files, SSH agent, host GitHub CLI credentials, privileged mode, GPU pass-through, host network, or production secrets are provided. Container isolation is not a hardware VM security boundary; if any untrusted writer or fork is present, or if enforced host/LAN isolation is unavailable, do **not** use this route. Keep GitHub-hosted or a dedicated externally isolated VM.

## Operator setup (on the actual Windows Docker Desktop host)

From a clean checkout of this repository, with Linux x64 containers and host `gh` authenticated as the repository owner (repository Administration: write for the short-lived registration token), and Python 3 installed:

```powershell
gh auth status
py -3 -B -m unittest discover -s ci/local_runner -p 'test_*.py'
docker build --pull=false -f ci/local_runner/Dockerfile -t math-screensaver-perf-runner:v1 ci/local_runner
docker build --pull=false -f ci/local_runner/Dockerfile.proxy -t math-screensaver-perf-proxy:v1 ci/local_runner
```

The build pulls signed Ubuntu packages, a pinned Actions runner archive (fixed SHA-256), and a versioned Rust installer with official checksum; Rust 1.101.0 is installed before jobs. Record image IDs and Mesa versions with the evidence. The image is for a trusted build on the host. Review new upstream action-runner versions and hashes if GitHub rejects the pinned runner with `--disableupdate`; never bypass it or install packages inside the unprivileged listener.

Reserve the physical host for the test: wait for all current Heimdall workers to finish, stop accepting new queued Heimdall work through the existing operator's normal controller controls **only if owner chooses**, do not terminate jobs, and avoid browsers, builds and GPU-heavy programs. The new script refuses visible active Heimdall job containers, but this is not a scheduler lock; the operator must ensure no other controller schedules work during this job. Choose two dedicated Docker VM logical CPUs on distinct physical cores if possible; ensure Docker Desktop has at least 8 GiB available plus host headroom. Record the CPU allocation, actual machine, and whether virtualization or competing workload is present.

Before use, externally enforce that the isolated internal Docker network cannot reach host services or the LAN (including Docker Desktop host-gateway/metadata endpoints); use a disposable Hyper-V worker instead if the host cannot enforce this. The script's synthetic network probes verify absence of an IPv4 default route and IPv6, blocked direct public TCP and narrow direct host/gateway TCP probes (135/445), and a proxy allowing only approved destinations. They are **not** proof that every host/LAN service is inaccessible. Do not mount accounts or Docker socket. Keep private fork workflow execution disabled. Runner labels are routing, not authorization: keep no persistent listener and do not register an ephemeral worker for an unreviewed workflow. A hostile repository writer could create a matching label; this private owner-only workflow requires trusted repository writers.

## Dispatch and register exactly one job

The workflow must first be reviewed and merged into `main` (GitHub requires a default-branch workflow for manual dispatch). It does not start automatically. For a trusted existing main merge, take the exact first parent; for an open same-repo PR into main, obtain and review the exact current merge commit and exact target SHA. **Owner decision, 2026-12-27:** one historical-main trial only, exact head `9d0084b81c607d8f8f366fa85e6fa3487bd26c74` and first parent `30b1280ef1b977751ee00e87aea5c31faaed661c`, with bounded Docker isolation and disclosed WSL firewall residual. No reuse for an open PR, other commit or future job; externally enforced isolation remains mandatory for those. The explicit `historical_main_trial` input validates that exact pair before checkout; do not dispatch a second trial without owner direction. Example replay of the first Rust merge:

```powershell
git fetch origin main
$head = "9d0084b81c607d8f8f366fa85e6fa3487bd26c74"
$base = (git rev-parse "$head^1").Trim()
$label = "math-screensaver-perf-" + ([guid]::NewGuid().ToString("N"))
gh workflow run rust-resource-local.yml --repo HerrIves/math-screensaver --ref main `
  -f base_sha=$base -f merge_sha=$head -f pr_number=0 `
  -f one_job_label=$label -f isolation_mode=historical_main_trial -f reviewed=true
gh run list --repo HerrIves/math-screensaver --workflow rust-resource-local.yml --limit 3
```

Use the newly queued run's ID, not an earlier run. For an approved open PR set its number instead of 0; workflow verifies exact current PR base and merge commit, same head repository and main target before checking out. If any revision changes, dispatch a new reviewed exact tree. The host launcher validates private owner-dispatched main workflow, one exact unique queued label and job, refuses active Heimdall workers, starts a separate internal and proxy network, verifies isolation, requests a short-lived repository registration token via host `gh`, and passes it via stdin (never logs it or asks the owner to send it). It destroys its named worker and networks after the run. The job checks exact merge first parent and trusted gate source and runs the same policy with no package installation during measurement.

```powershell
py -3 -B ci/local_runner/run_once.py --run-id <new-run-id> --label $label --cpuset 2,3 --exclusive-host
gh run view <new-run-id> --repo HerrIves/math-screensaver
```

Replace the example 2,3 with the verified dedicated CPU IDs. Register promptly after dispatch; an unmatched manually dispatched job waits without a runner, so cancel your own queued run if provisioning fails or no worker is available. Timeouts/cancellation may leave an offline runner registration; verify in [MathSaver runner settings](https://github.com/HerrIves/math-screensaver/settings/actions/runners) and remove only that exact disposable name after it is offline. Do not remove Heimdall runners or shared networks. No registration token, GitHub token or personal credentials belong in chat, documentation, logs or command-line arguments on the host.

## Evidence and limits

A local result is a separate manual qualification, not an automatic bypass of the required hosted result. Record workflow/job link, exact base and merge, A/A calibration resolution per metric, A/B medians, deterministic submitted work, all raw data and cleanup. The gate uses Mesa **software** Vulkan on the Docker VM, not the physical Windows Iris Xe GPU. It may still be unable to resolve the required resource changes; `measurement_unreliable` and inconclusive results are warnings that prove nothing, only a confirmed increase fails (see AGENTS.md). For actual Windows GPU usage run the existing same-device benchmark separately. Live host preflight on 2026-12-27: actual Docker Desktop 29.9.2, 8 VM logical CPUs, 16.6 GB VM memory. Both images built from exact PR #30 revision `a4ee04958522884c92d45642d19b44b1d2104236` (runner `sha256:eb3fc9574b18a2d3fbe9a03b94a1aae9405061e3d16b2f66e6578737533f425f`, proxy `sha256:f802538d84fa287c5ab3b8d06be9d350d0b0a23d8015b3e203af01a800bf42a5`). Windows checkout CRLF entrypoint defect was found, repaired with a narrow LF attribute and build normalization, and retested. Real unprivileged container probes passed: internal network true/IPv6 false, no default IPv4 route, direct public test blocked, known host/internal gateway listeners 135/445 unreachable, proxy rejected host/private targets and allowed GitHub/Cargo; no daemon socket. Entrypoint without a token exited with explicit error and code 2. Rust 1.101.0 and Mesa 25.2.8 verified; 4/4 synthetic tests passed under Windows Python launcher (`py -3`, Python 3.14.7; `python` alias was unavailable). Dedicated probe containers/networks removed. Heimdall queue and in-progress runs were zero at checks, controller retained running unchanged. WSL Hyper-V firewall was enabled but default outbound Allow and loopback enabled; bounded probes do not establish external host/LAN enforcement. No live registration, performance measurement or complete isolation qualification has been performed. An exclusive host window is still required; the above exact one-off owner decision accepts the disclosed residual for that single historical-main run only. Externally enforced isolation remains required for all other runs.
