"""Structured diagnostics, severity labels and output formatting."""

from __future__ import annotations

import json
import os
import sys
from dataclasses import dataclass
from typing import Any

from .config import normalize_severity

ORDER = {"suggestion": 0, "warning": 1, "critical": 2}
ANSI = {"blue": "34", "yellow": "33", "red": "31"}


@dataclass
class Finding:
    """One check or reconciliation finding."""

    severity: str
    check: str
    problem: str
    suggestion: str
    path: str | None = None
    line: int | None = None

    def as_dict(self) -> dict[str, Any]:
        """Return stable machine-readable finding fields."""
        result: dict[str, Any] = {
            "severity": normalize_severity(self.severity),
            "check": self.check,
            "problem": self.problem,
            "suggestion": self.suggestion,
        }

        if self.path is not None:
            result["path"] = self.path

        if self.line is not None:
            result["line"] = self.line

        return result


def should_color(mode: str) -> bool:
    """Decide whether ANSI colors should be emitted."""
    if mode == "always":
        return True

    if (
        mode == "never"
        or os.environ.get("NO_COLOR")
        or os.environ.get("TERM") == "dumb"
    ):
        return False

    return sys.stdout.isatty()


def severity_definition(config: dict[str, Any], severity: str) -> dict[str, Any]:
    """Read one severity's label, color and blocking flag."""
    severity = normalize_severity(severity)
    defaults = {
        "suggestion": {"label": "[SUGGESTION]", "color": "blue", "blocking": False},
        "warning": {"label": "[WARNING]", "color": "yellow", "blocking": False},
        "critical": {"label": "[CRITICAL]", "color": "red", "blocking": True},
    }
    table = config.get("severities", {}).get(severity)

    if isinstance(table, dict):
        merged = dict(defaults[severity])

        merged.update(table)

        return merged

    return defaults[severity]


def format_text(
    findings: list[Finding], config: dict[str, Any], color_mode: str = "auto"
) -> str:
    """Render findings with colored severity labels and separate suggestions."""
    color = should_color(color_mode)
    lines: list[str] = []

    for finding in findings:
        severity = normalize_severity(finding.severity)
        definition = severity_definition(config, severity)
        label = str(definition.get("label", f"[{severity.upper()}]"))

        if color:
            code = ANSI.get(str(definition.get("color")), "39")
            label = f"\033[{code}m{label}\033[0m"

        location = finding.path or ""

        if finding.line is not None:
            location = f"{location}:{finding.line}"

        header = f"{label} {location}".rstrip()

        lines.append(header)
        lines.append(f"  {finding.problem}")
        lines.append(f"  Try: {finding.suggestion}")

    return "\n".join(lines)


def format_report(
    findings: list[Finding],
    config: dict[str, Any],
    output_format: str = "text",
    color_mode: str = "auto",
    fail_on: str = "critical",
) -> tuple[str, int]:
    """Format findings and calculate the gate exit code."""
    normalized = [normalize_severity(finding.severity) for finding in findings]

    if output_format == "json":
        text = json.dumps([finding.as_dict() for finding in findings], indent=2)
    else:
        text = format_text(findings, config, color_mode=color_mode)
        counts = {severity: normalized.count(severity) for severity in ORDER}
        summary = (
            f"critical: {counts['critical']}  "
            f"warning: {counts['warning']}  "
            f"suggestion: {counts['suggestion']}"
        )

        if text:
            text += "\n\n" + summary
        else:
            text = summary

    fail_on = normalize_severity(fail_on)
    threshold = ORDER.get(fail_on, ORDER["critical"])
    failed = any(ORDER[severity] >= threshold for severity in normalized)

    return text, 1 if failed else 0
