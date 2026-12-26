#!/usr/bin/env python3
"""Fail if a tracked file holds an IPv4 address of a private network.

This repo is public. Its examples and tests once carried the addresses of a
real home network, which tells a stranger how that network is laid out and
gives whoever copies the example three hosts that never answer
(MON.PUBLICADDRESSES). RFC 5737 reserves addresses for documentation; use one:

    192.0.2.0/24    198.51.100.0/24    203.0.113.0/24

Refused, wherever it stands in a tracked file or in a file's name:

* four numbers with dots that lie in 10.x, 172.16-31.x, 192.168.x (RFC 1918),
  169.254.x (link-local) or 100.64-127.x (RFC 6598, which overlay networks
  hand out), with or without a port, a mask, leading zeros, or an
  IPv4-mapped IPv6 prefix;
* three numbers and a placeholder for the last (`{}`, `$i`, `%d`, `*`, `<n>`);
* the first three numbers alone where they name a home network (192.168.x);
* the same four numbers in Rust source, given to `new(` or `from([`.

There is no exception list: no test needs a private address today. The code
treats every LAN address alike, so a documentation address tests as much. A
test that one day judges a private range gets the first and the last address
of that range here, and nothing else.

What it cannot see: a machine's NAME, the last number of an address written
alone, or a private IPv6 address. Names and numbers cannot be listed here
either, since the list would publish them.

A finding is printed as file and line, never as the address: the output goes to
a public CI log. The addresses in the self-test are put together from pieces so
this file does not match itself.

Run with --self-test to check the checker.
"""

from __future__ import annotations

import re
import sys

from _index import tracked_files

OCTET_MAX = 255
# A number before the first one makes it part of a longer version (1.10.0.0.1).
DOTTED = re.compile(r"(?<!\d)(?<!\d\.)(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(?:(\d{1,3})(?!\d)|[{$%*<])")
HOME = re.compile(r"(?<!\d)(?<!\d\.)192\.168\.\d{1,3}(?!\d)")
IN_CODE = re.compile(r"(?:\bnew\(|\bfrom\(\s*\[)\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})\s*,\s*(\d{1,3})\s*[,)\]]")

# (first number, lowest second number, highest second number)
PRIVATE = (
    (10, 0, OCTET_MAX),
    (172, 16, 31),
    (192, 168, 168),
    (169, 254, 254),
    (100, 64, 127),
)


def is_private(octets: tuple[str | None, ...]) -> bool:
    """True for an address of a private network; False for a version number or a public address."""
    numbers = [int(o) for o in octets if o is not None]
    if max(numbers) > OCTET_MAX:
        return False
    return any(numbers[0] == first and low <= numbers[1] <= high for first, low, high in PRIVATE)


def holds_private(text: str) -> bool:
    if HOME.search(text):
        return True
    return any(is_private(m.groups()) for pattern in (DOTTED, IN_CODE) for m in pattern.finditer(text))


def offenders(files: list[tuple[str, str]]) -> list[tuple[str, int]]:
    """(path, line number) of every private address; line 0 is the file's own name."""
    hits: list[tuple[str, int]] = []
    for path, text in files:
        if holds_private(path):
            hits.append((path, 0))
        # UTF-16 text reads as ASCII once its NUL bytes are out.
        lines = text.replace("\0", "").splitlines()
        hits.extend((path, n) for n, line in enumerate(lines, 1) if holds_private(line))
    return hits


def dotted(*numbers: object) -> str:
    return ".".join(str(n) for n in numbers)


def self_test() -> int:
    planted = [
        ("first of 10/8", dotted(10, 0, 0, 0)),
        ("last of 10/8", dotted(10, 255, 255, 255)),
        ("first of 172.16/12", dotted(172, 16, 0, 0)),
        ("last of 172.16/12", dotted(172, 31, 255, 255)),
        ("first of 192.168/16", dotted(192, 168, 0, 0)),
        ("last of 192.168/16", dotted(192, 168, 255, 255)),
        ("link-local", dotted(169, 254, 7, 7)),
        ("overlay network", dotted(100, 64, 0, 1)),
        ("in a host key", "user@" + dotted(10, 1, 2, 3) + ":22"),
        ("in a cache file's name", "user@" + dotted(10, 1, 2, 3) + "_22.json"),
        ("at the end of a sentence", "It runs on " + dotted(10, 1, 2, 3) + "."),
        ("after an ellipsis", "..." + dotted(10, 1, 2, 3)),
        ("with a mask", dotted(172, 20, 0, 0) + "/16"),
        ("leading zeros", dotted("010", "001", "002", "003")),
        ("IPv4-mapped IPv6", "::ffff:" + dotted(10, 1, 2, 3)),
        ("a port after a dot", dotted(10, 1, 2, 3, 443)),
        ("a format's last number", dotted(10, 1, 2, "{}")),
        ("a shell's last number", dotted(10, 1, 2, "$i")),
        ("three numbers and a star", dotted(172, 16, 7, "*")),
        ("three numbers alone", "the " + dotted(192, 168, 7) + " network"),
        ("UTF-16 text", "\0".join(dotted(10, 1, 2, 3))),
        ("Rust, new", "Ipv4Addr::new(" + "10, 1, 2, 3)"),
        ("Rust, from", "IpAddr::from([" + "192, 168, 7, 7])"),
    ]
    for what, text in planted:
        if offenders([("README.md", f"first line\n{text}\n")]) != [("README.md", 2)]:
            print(f"self-test FAILED: a planted address was not reported: {what}")
            return 1
    if offenders([("fixtures/" + dotted(10, 1, 2, 3) + ".json", "{}")]) == []:
        print("self-test FAILED: an address in a file's name was not reported")
        return 1
    clean = [
        ("documentation addresses", "192.0.2.1 198.51.100.7:22 203.0.113.20"),
        ("loopback, any, broadcast", "127.0.0.1 0.0.0.0 255.255.255.255"),
        ("beside 172.16/12", dotted(172, 15, 0, 1) + " " + dotted(172, 32, 0, 1)),
        ("beside 100.64/10", dotted(100, 63, 0, 1) + " " + dotted(100, 128, 0, 1)),
        ("a three-part version", "gradle 10.0.2, aapt2 172.16.3"),
        ("a Windows build", "10.0.26100.1742"),
        ("a longer version", "1." + dotted(10, 0, 0, 1)),
        ("IPv6", "2001:db8::10:0:0:1 fd00::20 [::1]:8443"),
        ("numbers in a list", "visible(&lines, 10, 0, 0, 5) vec![10, 20, 20, 20]"),
    ]
    for what, text in clean:
        if offenders([("README.md", text)]):
            print(f"self-test FAILED: reported what is not a private address: {what}")
            return 1
    if verdict([("README.md", "multitop")]) != 1:
        print("self-test FAILED: an index without the example config passed")
        return 1
    print("self-test ok")
    return 0


# Where the addresses stood: an index without them is not this repo's tree, and
# a scan of it would pass on nothing.
SUBJECTS = ("config.example.toml", "README.md", "CHANGELOG.md", "crates/multitop/src/main.rs")


def verdict(files: list[tuple[str, str]]) -> int:
    """Exit code over `files`; an index missing a subject is refused, never clean."""
    read = {path for path, _ in files}
    missing = [s for s in SUBJECTS if s not in read]
    if missing:
        print(f"the index holds no {', '.join(missing)}: refusing, a scan without its subject passes nothing")
        return 1
    hits = offenders(files)
    for path, lineno in hits:
        # A name that holds an address is not printed either.
        print("a tracked file's NAME holds a private address" if lineno == 0 else f"{path}:{lineno}")
    if hits:
        print(f"lines with a private network address: {len(hits)} (use 192.0.2.x, 198.51.100.x or 203.0.113.x)")
        return 1
    print("no private network address in a tracked file")
    return 0


def main() -> int:
    if "--self-test" in sys.argv[1:]:
        return self_test()
    return verdict(tracked_files(binary=True))


if __name__ == "__main__":
    sys.exit(main())
