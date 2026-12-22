#!/usr/bin/env python3
"""Enforce the configured tracked-artifact policy on repository paths."""

from __future__ import annotations

import argparse
import fnmatch
import subprocess
import sys
import tomllib
from dataclasses import dataclass
from pathlib import Path, PurePosixPath

EXECUTABLE_MAGICS: tuple[bytes, ...] = (
    b"\x7fELF",
    b"MZ",
    b"\xfe\xed\xfa\xce",
    b"\xce\xfa\xed\xfe",
    b"\xfe\xed\xfa\xcf",
    b"\xcf\xfa\xed\xfe",
    b"\xca\xfe\xba\xbe",
    b"\xbe\xba\xfe\xca",
)
POLICY_KEYS = {
    "forbidden_globs",
    "forbidden_paths",
    "forbidden_extensions",
    "allowlist",
}


@dataclass(frozen=True)
class AllowEntry:
    """One reviewed repository-relative path allowed to hold binary content."""

    path: str
    reason: str = ""


@dataclass(frozen=True)
class Config:
    """Tracked-artifact settings loaded from a consumer policy file."""

    forbidden_globs: tuple[str, ...] = ()
    forbidden_extensions: tuple[str, ...] = ()
    allowlist: tuple[AllowEntry, ...] = ()


@dataclass(frozen=True)
class Failure:
    """One tracked-artifact policy finding."""

    path: str
    message: str

    def render(self) -> str:
        """Format the finding in deterministic repository-relative form."""

        return f"{self.path}: {self.message}"


def _string_list(value: object, key: str) -> tuple[str, ...]:
    """Validate one TOML list of non-empty strings."""

    if not isinstance(value, list) or any(
        not isinstance(item, str) or not item.strip() for item in value
    ):
        raise ValueError(f"policy.{key} must be a list of non-empty strings")

    return tuple(item.strip() for item in value)


def _allow_entry(raw: object) -> AllowEntry:
    """Validate one allowlist entry in string or table form."""

    if isinstance(raw, str):
        path = raw.strip()
        reason = ""
    elif isinstance(raw, dict):
        unknown = sorted(set(raw) - {"path", "reason"})

        if unknown:
            raise ValueError(f"unknown allowlist key(s): {', '.join(unknown)}")

        raw_path = raw.get("path")
        raw_reason = raw.get("reason", "")

        if not isinstance(raw_path, str):
            raise TypeError("allowlist entry needs a non-empty path")

        if not raw_path.strip():
            raise ValueError("allowlist entry needs a non-empty path")

        if not isinstance(raw_reason, str):
            raise TypeError("allowlist reason must be a string")

        path = raw_path.strip()
        reason = raw_reason.strip()
    else:
        raise TypeError("allowlist entries must be paths or tables")

    path = path.removeprefix("./")

    if not path or path.startswith("/") or "\\" in path:
        raise ValueError(f"allowlist path must be repository-relative: {path}")

    if ".." in PurePosixPath(path).parts:
        raise ValueError(f"allowlist path must not contain '..': {path}")

    if any(marker in path for marker in "*?[") and not reason:
        raise ValueError(
            f"wildcard allowlist entry needs a justification reason: {path}"
        )

    return AllowEntry(path=path, reason=reason)


def load_config(path: Path) -> Config:
    """Load tracked-artifact settings; missing or malformed files are errors."""

    if not path.exists():
        raise ValueError(f"missing artifact policy configuration: {path.name}")

    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        raise ValueError(f"invalid artifact policy configuration: {error}") from error

    if not isinstance(data, dict):
        raise TypeError("artifact policy configuration must be a TOML table")

    unexpected_top = sorted(set(data) - {"policy"})

    if unexpected_top:
        raise ValueError(f"unknown configuration key(s): {', '.join(unexpected_top)}")

    section = data.get("policy", {})

    if not isinstance(section, dict):
        raise TypeError("policy must be a TOML table")

    unknown = sorted(set(section) - POLICY_KEYS)

    if unknown:
        raise ValueError(f"unknown policy key(s): {', '.join(unknown)}")

    raw_globs = section.get("forbidden_globs", section.get("forbidden_paths", []))
    globs = _string_list(raw_globs, "forbidden_globs")
    raw_extensions = _string_list(
        section.get("forbidden_extensions", []), "forbidden_extensions"
    )
    extensions = tuple(
        (item if item.startswith(".") else f".{item}").lower()
        for item in raw_extensions
    )
    raw_allowlist = section.get("allowlist", [])

    if not isinstance(raw_allowlist, list):
        raise TypeError("policy.allowlist must be a list")

    allowlist = tuple(_allow_entry(item) for item in raw_allowlist)

    return Config(
        forbidden_globs=globs,
        forbidden_extensions=extensions,
        allowlist=allowlist,
    )


def tracked_entries(root: Path) -> list[str]:
    """Return tracked repository-relative files without gitlinks/submodules."""

    try:
        result = subprocess.run(
            ["git", "-C", str(root), "ls-files", "-s", "-z"],
            check=True,
            capture_output=True,
        )
    except (OSError, subprocess.CalledProcessError) as error:
        raise ValueError(f"cannot list tracked files: {error}") from error

    entries: list[str] = []

    for raw in result.stdout.split(b"\0"):
        if not raw:
            continue

        try:
            header, raw_path = raw.split(b"\t", 1)
            mode = header.split(b" ", 1)[0].decode("ascii")
            relative = raw_path.decode("utf-8", "surrogateescape")
        except (ValueError, UnicodeDecodeError) as error:
            raise ValueError(f"cannot parse tracked file entry: {error}") from error

        if mode == "160000":
            continue

        entries.append(relative)

    return sorted(set(entries))


def is_binary(data: bytes) -> bool:
    """Return whether content has NUL, invalid UTF-8 or executable magic."""

    if b"\0" in data or any(data.startswith(magic) for magic in EXECUTABLE_MAGICS):
        return True

    try:
        data.decode("utf-8")
    except UnicodeDecodeError:
        return True

    return False


def is_allowlisted(relative: str, config: Config) -> bool:
    """Return whether a path matches one reviewed allowlist entry."""

    return any(fnmatch.fnmatchcase(relative, entry.path) for entry in config.allowlist)


def check_file(relative: str, data: bytes, config: Config) -> Failure | None:
    """Return the first policy violation for one tracked file, if any."""

    for pattern in config.forbidden_globs:
        if fnmatch.fnmatchcase(relative, pattern):
            return Failure(relative, f"matches forbidden path pattern '{pattern}'")

    lowered = relative.lower()

    for extension in config.forbidden_extensions:
        if lowered.endswith(extension):
            return Failure(relative, f"uses forbidden extension '{extension}'")

    if is_binary(data) and not is_allowlisted(relative, config):
        return Failure(
            relative,
            "binary content is not in the reviewed allowlist",
        )

    return None


def find_failures(root: Path, config: Config) -> list[Failure]:
    """Check every tracked path and return sorted findings."""

    failures: list[Failure] = []

    for relative in tracked_entries(root):
        path = root / relative

        if not path.is_file():
            continue

        try:
            data = path.read_bytes()
        except OSError:
            continue

        failure = check_file(relative, data, config)

        if failure is not None:
            failures.append(failure)

    failures.sort(key=lambda failure: (failure.path, failure.message))

    return failures


def main(argv: list[str] | None = None) -> int:
    """Run the tracked-artifact check and return a process exit code."""

    parser = argparse.ArgumentParser(description=__doc__)

    parser.add_argument("--root", default=".", help="repository root to scan")
    parser.add_argument(
        "--config",
        default="artifact_policy.toml",
        help="tracked-artifact policy config path",
    )

    args = parser.parse_args(argv)
    root = Path(args.root).resolve()
    config_path = Path(args.config)

    if not config_path.is_absolute():
        config_path = root / config_path

    try:
        config = load_config(config_path)
        failures = find_failures(root, config)
    except ValueError as error:
        print(f"artifact_policy: {error}", file=sys.stderr)

        return 2

    for failure in failures:
        print(failure.render(), file=sys.stderr)

    if failures:
        print(f"artifact_policy: {len(failures)} finding(s)", file=sys.stderr)

        return 1

    print("artifact_policy: ok")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
