"""Verify the exact source marker displayed by the compiled Settings menu."""
import re


def verify_build_stamp(binary, revision, version):
    if not re.fullmatch(r"[0-9a-f]{40}", revision):
        raise ValueError("An exact source SHA is required for packaging")
    # The full-stop delimiter is part of the actual tooltip literal: dirty
    # source has a suffix before this delimiter and cannot pass as clean.
    marker = f"Source revision: {revision}.".encode("utf-8")
    label = f"v{version} · Build {revision[:8]}".encode("utf-8")
    if marker not in binary or label not in binary:
        raise ValueError("Binary build stamp does not match package version/revision; rebuild clean source with MATHSAVER_BUILD_STAMP=1")
