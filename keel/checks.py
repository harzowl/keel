"""Shared and local check execution."""

from __future__ import annotations

import fnmatch
import json
import re
import subprocess
import tempfile
from pathlib import Path
from typing import Any

from .config import REPO_ROOT, dump_toml, list_files, load_features, normalize_severity
from .diagnostics import Finding
from .reconcile import config_findings, validate_tool_requirements

FINDING_PATTERN = re.compile(
    r"^(?P<path>[^:]+):(?P<line>\d+): (?:(?P<kind>warning|suggestion): )?(?P<message>.*)$"
)


def matches_paths(root: Path, patterns: list[str], staged: bool) -> bool:
    """Return whether any repository file matches one of the configured globs."""
    if not patterns:
        return True

    files = list_files(root, staged=staged)

    return any(
        fnmatch.fnmatch(path, pattern) or fnmatch.fnmatch(Path(path).name, pattern)
        for path in files
        for pattern in patterns
    )


def run_local_checks(
    root: Path,
    config: dict[str, Any],
    active: list[str],
    *,
    features_dir: Path | None = None,
    staged: bool = False,
) -> list[Finding]:
    """Run configured repository-local checks and convert output to findings."""
    findings: list[Finding] = []

    for index, entry in enumerate(config.get("checks", {}).get("local_checks", [])):
        if not isinstance(entry, dict):
            continue

        check_id = str(entry.get("id", f"local.{entry.get('name', index)}"))
        severity = normalize_severity(str(entry.get("severity", "critical")))
        features = [str(item) for item in entry.get("features", [])]

        if features and not set(features) & set(active):
            continue

        patterns = [str(item) for item in entry.get("paths", [])]

        if not matches_paths(root, patterns, staged):
            continue

        command = [str(part) for part in entry.get("command", [])]

        if not command:
            continue

        default_problem = str(entry.get("problem", f"Local check {check_id} failed."))
        default_suggestion = str(
            entry.get("suggestion", "Fix the reported issue and rerun keel verify.")
        )
        result = subprocess.run(
            command,
            cwd=root,
            text=True,
            capture_output=True,
            check=False,
        )

        if result.returncode == 0:
            continue

        if str(entry.get("format", "text")) == "jsonl":
            parsed = 0

            for line in result.stdout.splitlines():
                line = line.strip()

                if not line.startswith("{"):
                    continue

                try:
                    payload = json.loads(line)
                except json.JSONDecodeError:
                    continue

                if not isinstance(payload, dict):
                    continue

                parsed += 1

                findings.append(
                    Finding(
                        normalize_severity(str(payload.get("severity", severity))),
                        check_id,
                        str(payload.get("problem", default_problem)),
                        str(payload.get("suggestion", default_suggestion)),
                        path=str(payload["path"]) if "path" in payload else None,
                        line=int(payload["line"]) if "line" in payload else None,
                    )
                )

            if parsed:
                continue

        detail = result.stdout.strip() or result.stderr.strip()
        problem = default_problem

        if detail:
            problem = f"{default_problem} ({detail.splitlines()[0]})"

        findings.append(Finding(severity, check_id, problem, default_suggestion))

    return findings


def run_shared_rust_checks(
    root: Path, config: dict[str, Any], active: list[str]
) -> list[Finding]:
    """Run the shared Rust analyzer once from the pinned keel checkout."""
    if "rust" not in active:
        return []

    manifest = REPO_ROOT / "helpers" / "rust" / "xtask-checks" / "Cargo.toml"

    if not manifest.exists():
        return []

    checks = config.get("checks", {})
    rust = checks.get("rust", {}) if isinstance(checks, dict) else {}
    feature_ids = set(load_features())
    excluded = {"local_checks", "severity", *feature_ids}
    xtask_config = (
        {key: value for key, value in checks.items() if key not in excluded}
        if isinstance(checks, dict)
        else {}
    )

    if isinstance(rust, dict):
        for key, value in rust.items():
            if key == "workspace":
                xtask_config["workspace"] = value
            else:
                xtask_config[key] = value

    roots = xtask_config.get("roots", ["src"])

    if not any((root / str(source_root)).is_dir() for source_root in roots):
        return []

    with tempfile.NamedTemporaryFile(
        mode="w", suffix=".toml", encoding="utf-8", delete=False
    ) as temporary:
        temporary.write(dump_toml(xtask_config))

        config_path = Path(temporary.name)

    try:
        result = subprocess.run(
            [
                "cargo",
                "run",
                "--quiet",
                "--manifest-path",
                str(manifest),
                "--",
                "check",
                "--config",
                str(config_path),
            ],
            cwd=root,
            text=True,
            capture_output=True,
            check=False,
        )
    finally:
        config_path.unlink(missing_ok=True)

    findings: list[Finding] = []

    for line in result.stderr.splitlines():
        match = FINDING_PATTERN.match(line.strip())

        if not match:
            continue

        kind = match.group("kind") or "critical"
        message = match.group("message")

        findings.append(
            Finding(
                "warning"
                if kind == "warning"
                else "suggestion"
                if kind == "suggestion"
                else "critical",
                f"rust.{kind if kind != 'critical' else 'check'}",
                message,
                "Resolve the reported Rust check issue in the owning code or adjust the reviewed configuration.",
                path=match.group("path"),
                line=int(match.group("line")),
            )
        )

    if result.returncode != 0 and not any(
        finding.severity == "critical" for finding in findings
    ):
        detail = (
            result.stderr.strip().splitlines()[-1]
            if result.stderr.strip()
            else "cargo check failed"
        )

        findings.append(
            Finding(
                "critical",
                "rust.check",
                f"Shared Rust checks failed: {detail}",
                "Run cargo check/clippy and fix the shared Rust check failure.",
            )
        )

    return findings


def verify_repository(
    root: Path,
    *,
    features_dir: Path | None = None,
    staged: bool = False,
) -> tuple[list[Finding], dict[str, Any]]:
    """Run repository conformance prerequisites, tool checks and local checks."""
    config, _overrides, features, active, findings = config_findings(
        root, staged, features_dir=features_dir
    )

    if findings:
        return findings, config

    findings.extend(validate_tool_requirements(root, config, active, features))
    findings.extend(run_shared_rust_checks(root, config, active))
    findings.extend(
        run_local_checks(
            root,
            config,
            active,
            features_dir=features_dir,
            staged=staged,
        )
    )

    return findings, config
