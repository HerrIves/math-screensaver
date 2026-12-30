"""Verify the exact source marker reported by the compiled Settings code."""
from pathlib import Path
import re
import subprocess
import tempfile


def verify_build_stamp(binary, revision, version):
    if not re.fullmatch(r"[0-9a-f]{40}", revision):
        raise ValueError("An exact source SHA is required for packaging")
    binary = Path(binary).resolve(strict=True)
    before = binary.read_bytes()
    marker = f"Source revision: {revision}."
    label = f"v{version} · Build {revision[:8]}"
    expected = f"{label}\n{marker}\n".encode("utf-8")
    # Execute only a trusted, locally built package input. The report uses
    # a new file rather than stdout (the Windows executable is GUI subsystem).
    with tempfile.TemporaryDirectory(prefix="mathsaver-build-info-") as directory:
        report = Path(directory) / "build-info.txt"
        try:
            subprocess.run([str(binary), "--build-info", str(report)], cwd=directory,
                           check=True, timeout=30, capture_output=True)
            actual = report.read_bytes()
        except (OSError, subprocess.SubprocessError) as error:
            raise ValueError("Binary build-info command failed") from error
    if actual != expected:
        raise ValueError(f"Binary build stamp mismatch: expected {expected!r}, reported {actual[:256]!r}; rebuild clean source with MATHSAVER_BUILD_STAMP=1")
    if binary.read_bytes() != before:
        raise ValueError("Binary changed during build-info verification")
    return before
