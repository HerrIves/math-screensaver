"""Hardened allowlist CONNECT proxy for isolated Docker CI workers (stdlib only)."""
from __future__ import annotations

import ipaddress
import re
import select
import socket
import sys
from collections.abc import Callable
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

ALLOWED_EXACT_HOSTS = frozenset({
    "github.com",
    "api.github.com",
    "codeload.github.com",
    "raw.githubusercontent.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "github-releases.githubusercontent.com",
    "uploads.github.com",
    "index.crates.io",
    "static.crates.io",
    "crates.io",
})

ALLOWED_HOST_PATTERNS = (
    re.compile(r"^[a-z0-9-]+(?:\.[a-z0-9-]+)*\.actions\.githubusercontent\.com$"),
    re.compile(r"^productionresultssa[0-9]+\.blob\.core\.windows\.net$"),
)

_HOSTNAME_RE = re.compile(r"^[a-z0-9](?:[a-z0-9.-]*[a-z0-9])?$")


def is_allowed_host(host: str) -> bool:
    """Return True only when host matches the reviewed CI egress allowlist."""
    if not host or any(ch.isspace() for ch in host) or "/" in host or ":" in host:
        return False
    normalized = host.rstrip(".").lower()
    if not normalized or ".." in normalized or not _HOSTNAME_RE.fullmatch(normalized):
        return False
    try:
        ipaddress.ip_address(normalized)
    except ValueError:
        pass
    else:
        return False
    if normalized in ALLOWED_EXACT_HOSTS:
        return True
    return any(pattern.fullmatch(normalized) is not None for pattern in ALLOWED_HOST_PATTERNS)


def is_public_ipv4(address: str) -> bool:
    """Return True only for globally routable public IPv4 addresses."""
    try:
        ip = ipaddress.ip_address(address)
    except ValueError:
        return False
    if not isinstance(ip, ipaddress.IPv4Address):
        return False
    # Explicitly exclude CGNAT (100.64.0.0/10, e.g. Tailscale), loopback, RFC1918, link-local, etc.
    cgnat = ipaddress.IPv4Network("100.64.0.0/10")
    return (
        ip.is_global
        and ip not in cgnat
        and not (
            ip.is_private
            or ip.is_loopback
            or ip.is_link_local
            or ip.is_multicast
            or ip.is_reserved
            or ip.is_unspecified
        )
    )


def resolve_public_ipv4(
    host: str,
    port: int = 443,
    *,
    resolver: Callable[..., list[tuple]] = socket.getaddrinfo,
) -> str:
    """Resolve host to IPv4 and reject if empty or if any returned IP is non-public."""
    if not is_allowed_host(host):
        raise PermissionError(f"Host not allowed: {host}")
    if port != 443:
        raise PermissionError(f"Port not allowed: {port}")
    records = resolver(host, port, socket.AF_INET, socket.SOCK_STREAM)
    addresses = [str(record[4][0]) for record in records]
    if not addresses:
        raise PermissionError(f"No IPv4 addresses resolved for {host}")
    for addr in addresses:
        if not is_public_ipv4(addr):
            raise PermissionError(f"Non-public address {addr} resolved for {host}")
    return addresses[0]


def parse_connect_target(path: str) -> tuple[str, int]:
    """Parse and validate a CONNECT authority target (`host:443`)."""
    if not path or any(ch.isspace() for ch in path):
        raise ValueError("Invalid CONNECT target")
    host, sep, port_text = path.rpartition(":")
    if not sep or not host or not port_text.isdigit():
        raise ValueError("CONNECT target must be host:port")
    port = int(port_text)
    if port != 443:
        raise PermissionError(f"Only port 443 is allowed, got {port}")
    if not is_allowed_host(host):
        raise PermissionError(f"Host not in allowlist: {host}")
    return host.rstrip(".").lower(), port


class AllowlistProxyHandler(BaseHTTPRequestHandler):
    """Minimal HTTP CONNECT proxy enforcing the CI hostname and public-IPv4 allowlist."""

    protocol_version = "HTTP/1.1"

    def _reject(self) -> None:
        self.send_error(403, "Forbidden")

    def do_GET(self) -> None:  # noqa: N802
        self._reject()

    def do_POST(self) -> None:  # noqa: N802
        self._reject()

    def do_PUT(self) -> None:  # noqa: N802
        self._reject()

    def do_DELETE(self) -> None:  # noqa: N802
        self._reject()

    def do_HEAD(self) -> None:  # noqa: N802
        self._reject()

    def do_OPTIONS(self) -> None:  # noqa: N802
        self._reject()

    def do_PATCH(self) -> None:  # noqa: N802
        self._reject()

    def do_CONNECT(self) -> None:  # noqa: N802
        try:
            host, port = parse_connect_target(self.path)
            target_ip = resolve_public_ipv4(host, port)
        except PermissionError:
            self.send_error(403, "Forbidden")
            return
        except (ValueError, OSError):
            self.send_error(400, "Bad Request")
            return

        try:
            with socket.create_connection((target_ip, port), timeout=15) as upstream:
                self.send_response(200, "Connection Established")
                self.end_headers()
                self.connection.setblocking(False)
                upstream.setblocking(False)
                peers = {self.connection: upstream, upstream: self.connection}
                while True:
                    readable, _, exceptional = select.select(list(peers), [], list(peers), 120)
                    if exceptional or not readable:
                        return
                    for source in readable:
                        try:
                            data = source.recv(65536)
                        except BlockingIOError:
                            continue
                        if not data:
                            return
                        dest = peers[source]
                        dest.setblocking(True)
                        try:
                            dest.sendall(data)
                        finally:
                            dest.setblocking(False)
        except OSError:
            try:
                self.send_error(502, "Bad Gateway")
            except OSError:
                pass

    def log_message(self, format: str, *args: object) -> None:
        # Emit minimal non-credential status lines only.
        sys.stderr.write(f"ci-proxy: {format % args}\n")


def main() -> None:
    ThreadingHTTPServer.allow_reuse_address = True
    server = ThreadingHTTPServer(("0.0.0.0", 8080), AllowlistProxyHandler)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
