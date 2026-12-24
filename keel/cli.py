"""Command-line interface for Keel."""

from __future__ import annotations

import argparse
import sys
from pathlib import Path
from typing import Any

from . import __version__
from .checks import verify_repository
from .config import (
    DATA_DIR,
    DEFAULT_CONFIG_PATH,
    deep_merge,
    detect_active_features,
    dump_toml,
    effective_config,
    list_files,
    load_features,
    load_toml,
    normalize_severity,
    validate_overrides,
)
from .diagnostics import Finding, format_report
from .reconcile import (
    check_repository,
    load_state,
    reconcile,
)


def write_overrides(root: Path, overrides: dict[str, Any]) -> None:
    """Write the committed override-only configuration."""
    path = root / DEFAULT_CONFIG_PATH

    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(dump_toml(overrides), encoding="utf-8")


def set_dotted(mapping: dict[str, Any], dotted: str, value: Any) -> None:
    """Assign a dotted key in a nested mapping."""
    current = mapping
    parts = dotted.split(".")

    for part in parts[:-1]:
        child = current.get(part)

        if not isinstance(child, dict):
            child = {}
            current[part] = child

        current = child

    current[parts[-1]] = value


def print_report(
    findings: list[Finding],
    config: dict[str, Any],
    args: argparse.Namespace,
    *,
    default_fail_on: str = "critical",
) -> int:
    """Print findings and return the gate exit code."""
    output_format = getattr(args, "format", "text")
    color_mode = getattr(args, "color", "auto")
    fail_on = getattr(args, "fail_on", None) or default_fail_on

    if getattr(args, "strict", False):
        fail_on = "suggestion"

    text, code = format_report(
        findings,
        config,
        output_format=output_format,
        color_mode=color_mode,
        fail_on=normalize_severity(fail_on),
    )

    print(text)

    return code


def prompt_required(feature: str, setting: str) -> str:
    """Prompt until a required value is provided."""
    while True:
        try:
            value = input(f"{feature} requires {setting}: ").strip()
        except EOFError:
            return ""

        if value:
            return value

        print("A value is required.", file=sys.stderr)


def active_preview(
    root: Path,
    features_dir: Path | None,
    overrides: dict[str, Any],
) -> tuple[dict[str, Any], dict[str, Any], list[str], list[str]]:
    """Compute features for init/configure before writing config."""
    features = load_features(features_dir)
    base = load_toml(DATA_DIR / "base.toml")
    schema = base

    for feature in features.values():
        schema = deep_merge(schema, feature.settings)

    errors = validate_overrides(overrides, schema, features)
    modes = deep_merge(base.get("features", {}), overrides.get("features", {}))
    active, detection_errors = detect_active_features(
        list_files(root, staged=False), features, modes
    )

    return schema, features, active, errors + detection_errors


def fill_required(
    root: Path,
    features_dir: Path | None,
    overrides: dict[str, Any],
    *,
    non_interactive: bool,
    yes: bool,
    feature_filter: str | None = None,
) -> tuple[dict[str, Any], list[Finding]]:
    """Prompt for or report missing required feature settings."""
    _schema, features, active, errors = active_preview(root, features_dir, overrides)
    findings = [
        Finding(
            "critical",
            "config",
            error,
            "Fix .keel/config.toml and rerun the command.",
            path=".keel/config.toml",
        )
        for error in errors
    ]

    if findings:
        return overrides, findings

    interactive = not non_interactive and sys.stdin.isatty() and not yes

    for feature_id in active:
        if feature_filter and feature_id != feature_filter:
            continue

        feature = features[feature_id]

        for setting in feature.required_settings:
            current: Any = overrides
            present = True

            for part in setting.split("."):
                if isinstance(current, dict) and part in current:
                    current = current[part]
                else:
                    present = False

                    break

            if present and current not in (None, "", []):
                continue

            if (
                feature_filter is None
                and setting == "checks.rust.workspace.package.facade_package"
            ):
                base_value = (
                    deep_merge(load_toml(DATA_DIR / "base.toml"), feature.settings)
                    .get("checks", {})
                    .get("rust", {})
                    .get("workspace", {})
                    .get("package", {})
                    .get("facade_package")
                )

                if base_value:
                    continue

            if interactive:
                value = prompt_required(feature_id, setting)
            else:
                value = ""

            if not value:
                findings.append(
                    Finding(
                        "critical",
                        "config.required",
                        f"Feature {feature_id} requires {setting}, but no value was provided.",
                        f"Pass the value as a flag/config override or run keel configure {feature_id}.",
                        path=".keel/config.toml",
                    )
                )
            else:
                set_dotted(overrides, setting, value)

    return overrides, findings


def command_init(args: argparse.Namespace) -> int:
    """Initialize keel configuration, hooks and detected features."""
    root = Path.cwd()
    features_dir = Path(args.features_dir) if args.features_dir else None
    overrides = load_toml(root / DEFAULT_CONFIG_PATH)

    for feature_id in args.feature or []:
        set_dotted(overrides, f"features.{feature_id}", True)

    if args.facade:
        set_dotted(
            overrides,
            "checks.rust.workspace.package.facade_package",
            args.facade,
        )

    overrides, findings = fill_required(
        root,
        features_dir,
        overrides,
        non_interactive=args.non_interactive,
        yes=args.yes,
    )

    if findings:
        return print_report(findings, load_toml(DATA_DIR / "base.toml"), args)

    if not overrides:
        overrides = {"schema": 1}
    else:
        overrides.setdefault("schema", 1)

    write_overrides(root, overrides)

    if (root / ".git").exists() or (root / ".git").is_file():
        import subprocess

        subprocess.run(
            ["git", "-C", str(root), "config", "core.hooksPath", ".githooks"],
            capture_output=True,
            text=True,
            check=False,
        )

    reconcile_findings, changed = reconcile(
        root,
        features_dir=features_dir,
        tool_path=args.keel_path,
    )
    config, _overrides, _features, active, _errors = effective_config(
        root, features_dir=features_dir
    )

    if reconcile_findings:
        return print_report(reconcile_findings, config, args)

    print(f"Initialized keel with features: {', '.join(active)}")

    if changed:
        print(f"Created or updated: {', '.join(changed)}")

    return 0


def command_configure(args: argparse.Namespace) -> int:
    """Interactively fill missing required config values."""
    root = Path.cwd()
    features_dir = Path(args.features_dir) if args.features_dir else None
    overrides = load_toml(root / DEFAULT_CONFIG_PATH)

    if args.facade:
        set_dotted(
            overrides,
            "checks.rust.workspace.package.facade_package",
            args.facade,
        )

    overrides, findings = fill_required(
        root,
        features_dir,
        overrides,
        non_interactive=args.non_interactive,
        yes=args.yes,
        feature_filter=args.feature,
    )
    config = load_toml(DATA_DIR / "base.toml")

    if findings:
        return print_report(findings, config, args)

    overrides.setdefault("schema", 1)
    write_overrides(root, overrides)
    print("Updated .keel/config.toml")

    return 0


def command_apply(args: argparse.Namespace) -> int:
    """Reconcile repository files to the detected feature set."""
    root = Path.cwd()
    features_dir = Path(args.features_dir) if args.features_dir else None
    findings, changed = reconcile(
        root,
        features_dir=features_dir,
        staged=args.staged,
    )
    config, _overrides, _features, _active, _errors = effective_config(
        root, features_dir=features_dir, staged=args.staged
    )

    if findings:
        return print_report(findings, config, args)

    if changed:
        print("Reconciled: " + ", ".join(changed))
    else:
        print("Repository is already consistent.")

    return 0


def command_plan(args: argparse.Namespace) -> int:
    """Show the reconciliation diff without writing files."""
    root = Path.cwd()
    features_dir = Path(args.features_dir) if args.features_dir else None
    findings, changed = reconcile(
        root,
        features_dir=features_dir,
        staged=args.staged,
        dry_run=True,
    )
    config, _overrides, _features, _active, _errors = effective_config(
        root, features_dir=features_dir, staged=args.staged
    )

    if findings:
        return print_report(findings, config, args)

    if changed:
        for path in changed:
            print(f"would update {path}")
    else:
        print("No changes.")

    return 0


def command_check(args: argparse.Namespace) -> int:
    """Check repository conformance without writing."""
    root = Path.cwd()
    features_dir = Path(args.features_dir) if args.features_dir else None
    findings, config = check_repository(
        root, features_dir=features_dir, staged=args.staged
    )

    return print_report(findings, config, args)


def command_verify(args: argparse.Namespace) -> int:
    """Run configured checks for active features."""
    root = Path.cwd()
    features_dir = Path(args.features_dir) if args.features_dir else None
    findings, config = verify_repository(
        root, features_dir=features_dir, staged=args.staged
    )

    return print_report(findings, config, args)


def command_features(args: argparse.Namespace) -> int:
    """Print active detected feature IDs separated by spaces."""
    root = Path.cwd()
    features_dir = Path(args.features_dir) if args.features_dir else None
    _config, _overrides, _features, active, _errors = effective_config(
        root, features_dir=features_dir
    )

    print(" ".join(active))

    return 0


def command_status(args: argparse.Namespace) -> int:
    """Print detected features and recorded state."""
    root = Path.cwd()
    features_dir = Path(args.features_dir) if args.features_dir else None
    _config, _overrides, _features, active, errors = effective_config(
        root, features_dir=features_dir
    )
    state = load_state(root)

    print(f"detected features: {', '.join(active) if active else '(none)'}")
    print(
        f"recorded features: {', '.join(state.get('features', [])) if state.get('features') else '(none)'}"
    )
    print(f"config overrides: {DEFAULT_CONFIG_PATH}")

    if errors:
        print(f"config errors: {len(errors)}")

    return 0


def print_settings(data: dict[str, Any], prefix: str = "") -> list[str]:
    """Flatten settings paths for `keel config list`."""
    lines = []

    for key in sorted(data):
        value = data[key]
        path = f"{prefix}.{key}" if prefix else key

        if isinstance(value, dict):
            lines.extend(print_settings(value, path))
        else:
            lines.append(f"{path} = {value!r}")

    return lines


def command_config(args: argparse.Namespace) -> int:
    """Inspect default, override and effective configuration."""
    root = Path.cwd()
    features_dir = Path(args.features_dir) if args.features_dir else None

    if args.config_command == "list":
        base = load_toml(DATA_DIR / "base.toml")
        features = load_features(features_dir)

        for line in print_settings(base):
            print(line)

        for feature_id in sorted(features):
            for line in print_settings(
                features[feature_id].settings, f"feature:{feature_id}"
            ):
                print(line)

        return 0

    if args.effective:
        config, _overrides, _features, _active, _errors = effective_config(
            root, features_dir=features_dir
        )

        print(dump_toml(config), end="")
    else:
        overrides = load_toml(root / DEFAULT_CONFIG_PATH)

        print(dump_toml(overrides), end="")

    return 0


def command_hook(args: argparse.Namespace) -> int:
    """Run hook mode without prompting."""
    root = Path.cwd()
    features_dir = Path(args.features_dir) if args.features_dir else None

    if args.hook_name == "pre-commit":
        apply_findings, changed = reconcile(
            root, features_dir=features_dir, staged=True
        )
        config = load_toml(DATA_DIR / "base.toml")

        if apply_findings:
            return print_report(apply_findings, config, args)

        findings, config = check_repository(
            root, features_dir=features_dir, staged=True
        )

        if findings:
            return print_report(findings, config, args)

        verify_findings, config = verify_repository(
            root, features_dir=features_dir, staged=True
        )

        if verify_findings:
            return print_report(verify_findings, config, args)

        if changed:
            print(f"keel reconciled: {', '.join(changed)}")

        return 0

    if args.hook_name == "pre-push":
        check_findings, config = check_repository(
            root, features_dir=features_dir, staged=False
        )

        if check_findings:
            return print_report(check_findings, config, args)

        findings, config = verify_repository(
            root, features_dir=features_dir, staged=False
        )

        return print_report(findings, config, args)

    return 2


def add_report_options(parser: argparse.ArgumentParser) -> None:
    """Add diagnostic output and gate options."""
    parser.add_argument("--format", choices=["text", "json"], default="text")
    parser.add_argument("--color", choices=["auto", "always", "never"], default="auto")
    parser.add_argument(
        "--fail-on",
        choices=["suggestion", "warning", "critical", "error"],
        default="critical",
    )
    parser.add_argument("--strict", action="store_true")
    parser.add_argument("--features-dir", default=None, help=argparse.SUPPRESS)


def build_parser() -> argparse.ArgumentParser:
    """Build the CLI parser."""
    parser = argparse.ArgumentParser(prog="keel")

    parser.add_argument("--version", action="version", version=__version__)

    subparsers = parser.add_subparsers(dest="command", required=True)

    init_parser = subparsers.add_parser(
        "init", help="initialize keel in this repository"
    )

    init_parser.add_argument("--feature", action="append", default=[])
    init_parser.add_argument("--facade")
    init_parser.add_argument("--keel-path", default="docs/keel")
    init_parser.add_argument("--non-interactive", action="store_true")
    init_parser.add_argument("--yes", action="store_true")
    init_parser.add_argument("--features-dir", default=None, help=argparse.SUPPRESS)
    init_parser.set_defaults(handler=command_init)

    configure = subparsers.add_parser(
        "configure", help="configure missing required values"
    )

    configure.add_argument("feature", nargs="?")
    configure.add_argument("--facade")
    configure.add_argument("--non-interactive", action="store_true")
    configure.add_argument("--yes", action="store_true")
    configure.add_argument("--features-dir", default=None, help=argparse.SUPPRESS)
    configure.set_defaults(handler=command_configure)

    for name, handler in (
        ("apply", command_apply),
        ("plan", command_plan),
        ("check", command_check),
        ("verify", command_verify),
    ):
        command = subparsers.add_parser(name)

        command.add_argument("--staged", action="store_true")
        add_report_options(command)
        command.set_defaults(handler=handler)

    features = subparsers.add_parser("features", help="print detected features")

    features.add_argument("--features-dir", default=None, help=argparse.SUPPRESS)
    features.set_defaults(handler=command_features)

    status = subparsers.add_parser("status", help="show feature and state status")

    status.add_argument("--features-dir", default=None, help=argparse.SUPPRESS)
    status.set_defaults(handler=command_status)

    config = subparsers.add_parser("config", help="inspect configuration")

    config.add_argument("config_command", choices=["list", "dump"])
    config.add_argument("--effective", action="store_true")
    config.add_argument("--features-dir", default=None, help=argparse.SUPPRESS)
    config.set_defaults(handler=command_config)

    hook = subparsers.add_parser("hook", help=argparse.SUPPRESS)

    hook.add_argument("hook_name", choices=["pre-commit", "pre-push"])
    hook.add_argument("hook_args", nargs="*")
    add_report_options(hook)
    hook.set_defaults(handler=command_hook)

    return parser


def main(argv: list[str] | None = None) -> int:
    """Run one CLI command."""
    parser = build_parser()
    args = parser.parse_args(argv)

    return int(args.handler(args))
