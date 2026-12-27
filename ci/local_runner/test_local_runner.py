import copy
import unittest
from unittest.mock import patch
from run_once import REQUIRED, REPO, WORKFLOW, validate_queued, start_worker
from proxy import is_allowed_host, is_public_ipv4, parse_connect_target


class QueueTests(unittest.TestCase):
    def setUp(self):
        self.label = "math-screensaver-perf-" + "a"*32
        self.repo = {"full_name": REPO, "private": True}
        self.run = {"event": "workflow_dispatch", "head_branch": "main", "path": WORKFLOW,
                    "actor": {"login": "HerrIves"}, "triggering_actor": {"login": "HerrIves"}}
        self.job = {"id": 123, "name": "Rust paired resource qualification (local)",
                    "status": "queued", "labels": list(REQUIRED | {self.label})}

    def test_exact_owner_job(self):
        self.assertEqual(validate_queued(self.repo, self.run, [self.job], self.label),123)

    def test_reject_wrong_repository_public_or_wrong_event(self):
        for field, value in [("private", False), ("full_name", "HerrIves/Heimdall")]:
            repo = {**self.repo, field: value}
            with self.assertRaises(ValueError):
                validate_queued(repo,self.run,[self.job],self.label)
        for field,value in [("event","pull_request"),("head_branch","other"),
                            ("path",".github/workflows/other.yml"),
                            ("actor",{"login":"someone"}),("triggering_actor",{"login":"other"})]:
            run = {**self.run,field:value}
            with self.assertRaises(ValueError):
                validate_queued(self.repo,run,[self.job],self.label)

    def test_reject_other_label_unqueued_and_ambiguous(self):
        for job in [{**self.job,"labels":list(REQUIRED)}, {**self.job,"status":"in_progress"}]:
            with self.assertRaises(ValueError):
                validate_queued(self.repo,self.run,[job],self.label)
        with self.assertRaises(ValueError):
            validate_queued(self.repo,self.run,[self.job,self.job],self.label)

    def test_worker_stdin_uses_binary_single_lf_on_windows_too(self):
        with patch("run_once.subprocess.run") as run:
            start_worker(["docker", "run"], "synthetic-token")
            run.assert_called_once_with(["docker", "run"], check=True,
                                        input=b"synthetic-token\n", timeout=3900)
        for token in ("bad\r\n", "bad token", "", "non-\u00e4scii"):
            with patch("run_once.subprocess.run") as run:
                with self.assertRaises(ValueError):
                    start_worker(["docker", "run"], token)
                run.assert_not_called()

    def test_egress_uses_only_needed_hosts(self):
        for h in ("api.github.com","index.crates.io","static.crates.io"):
            self.assertTrue(is_allowed_host(h))
            self.assertEqual(parse_connect_target(h+":443"),(h,443))
        for h in ("host.docker.internal","127.0.0.1","100.64.0.1","pypi.org","registry.npmjs.org"):
            self.assertFalse(is_allowed_host(h))
            with self.assertRaises(PermissionError):
                parse_connect_target(h+":443")
        for ip in ("127.0.0.1","192.168.1.1","100.64.0.1","169.254.1.1"):
            self.assertFalse(is_public_ipv4(ip))


if __name__ == "__main__":
    unittest.main()
