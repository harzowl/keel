"""Configuration loading, feature detection, inheritance and validation."""

from __future__ import annotations

import fnmatch
import json
import tomllib
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parents[1]
DATA_DIR = Path(__file__).resolve().parent / "data"
DEFAULT_CONFIG_PATH = Path(".keel/config.toml")
DEFAULT_STATE_PATH = Path(".keel/state.toml")

SEVERITIES = ("suggestion", "warning", "critical")
LOCAL_CHECK_FIELDS = {
    "id",
    "name",
    "command",
    "severity",
    "features",
    "paths",
    "format",
    "problem",
    "suggestion",
    "requires",
}


@dataclass
class Feature:
    """One detected repository feature and its data."""

    id: str
    root: Path
    always: bool = False
    detect_names: list[str] = field(default_factory=list)
    detect_suffixes: list[str] = field(default_factory=list)
    detect_globs: list[str] = field(default_factory=list)
    requires: list[str] = field(default_factory=list)
    required_settings: list[str] = field(default_factory=list)
    optional_settings: list[str] = field(default_factory=list)
    nix_packages: list[str] = field(default_factory=list)
    array_table_fields: dict[str, set[str]] = field(default_factory=dict)
    settings: dict[str, Any] = field(default_factory=dict)


def load_toml(path: Path) -> dict[str, Any]:
    """Read one TOML file, returning an empty mapping when absent."""
    if not path.exists():
        return {}

    return tomllib.loads(path.read_text(encoding="utf-8"))


def deep_merge(base: Any, overrides: Any) -> Any:
    """Merge mappings recursively; scalars and arrays replace inherited values."""
    if isinstance(base, dict) and isinstance(overrides, dict):
        result = {
            key: deep_merge(value, overrides[key]) if key in overrides else value
            for key, value in base.items()
        }

        for key, value in overrides.items():
            if key not in result:
                result[key] = value

        return result

    return overrides


def dump_toml(data: dict[str, Any]) -> str:
    """Serialize a configuration mapping as deterministic TOML."""
    lines: list[str] = []

    def emit_value(value: Any) -> str:
        if isinstance(value, bool):
            return "true" if value else "false"

        if isinstance(value, str):
            return json.dumps(value)

        if isinstance(value, (int, float)):
            return str(value)

        if isinstance(value, list) and not any(
            isinstance(item, dict) for item in value
        ):
            return "[" + ", ".join(emit_value(item) for item in value) + "]"

        return json.dumps(value)

    def emit_table(
        values: dict[str, Any], path: list[str], array_entry: bool = False
    ) -> None:
        scalars = []
        tables = []
        arrays = []

        for key, value in values.items():
            if isinstance(value, dict):
                tables.append((key, value))
            elif (
                isinstance(value, list)
                and value
                and all(isinstance(item, dict) for item in value)
            ):
                arrays.append((key, value))
            else:
                scalars.append((key, value))

        if path and (array_entry or scalars):
            prefix = "[[" if array_entry else "["
            suffix = "]]" if array_entry else "]"

            lines.append(prefix + ".".join(path) + suffix)

        for key, value in scalars:
            lines.append(f"{key} = {emit_value(value)}")

        for key, value in tables:
            if path:
                lines.append("")

            emit_table(value, [*path, key])

        for key, value in arrays:
            for index, item in enumerate(value):
                if path or index:
                    lines.append("")

                emit_table(item, [*path, key], array_entry=True)

    emit_table(data, [])

    return "\n".join(lines).strip() + "\n"


def load_features(features_dir: Path | None = None) -> dict[str, Feature]:
    """Load feature manifests and their settings; files are the source of truth."""
    root = features_dir or (REPO_ROOT / "features")
    features: dict[str, Feature] = {}

    for manifest_path in sorted(root.glob("*/feature.toml")):
        data = load_toml(manifest_path)
        feature_id = str(data["id"])
        feature_root = manifest_path.parent
        array_fields: dict[str, set[str]] = {}

        for entry in data.get("array_table_fields", []):
            array_fields[str(entry["path"])] = {
                str(field_name) for field_name in entry.get("fields", [])
            }

        features[feature_id] = Feature(
            id=feature_id,
            root=feature_root,
            always=bool(data.get("always", False)),
            detect_names=[str(item) for item in data.get("detect_names", [])],
            detect_suffixes=[str(item) for item in data.get("detect_suffixes", [])],
            detect_globs=[str(item) for item in data.get("detect_globs", [])],
            requires=[str(item) for item in data.get("requires", [])],
            required_settings=[str(item) for item in data.get("required_settings", [])],
            optional_settings=[str(item) for item in data.get("optional_settings", [])],
            nix_packages=[str(item) for item in data.get("nix_packages", [])],
            array_table_fields=array_fields,
            settings=load_toml(feature_root / "settings.toml"),
        )

    return features


def load_tool_catalog() -> dict[str, dict[str, Any]]:
    """Load tool requirement mappings."""
    data = load_toml(DATA_DIR / "tools.toml")

    return {str(key): value for key, value in data.get("tools", {}).items()}


def list_files(root: Path, staged: bool = False) -> list[str]:
    """Return repository-relative files from the index/staged tree or worktree."""
    import subprocess

    if (root / ".git").exists() or (root / ".git").is_file():
        args = ["git", "-C", str(root), "ls-files"]

        if not staged:
            args.extend(["--cached", "--others", "--exclude-standard"])
        else:
            args.append("--cached")

        result = subprocess.run(args, capture_output=True, text=True, check=False)

        if result.returncode == 0:
            return sorted(
                path
                for path in result.stdout.splitlines()
                if path and not path.startswith(".keel/")
            )

    ignored = {".git", "target", "__pycache__", ".ruff_cache", "node_modules"}
    files = []

    for path in root.rglob("*"):
        if not path.is_file() or any(part in ignored for part in path.parts):
            continue

        rel = path.relative_to(root).as_posix()

        if rel.startswith(".keel/"):
            continue

        files.append(rel)

    return sorted(files)


def detect_active_features(
    files: list[str],
    features: dict[str, Feature],
    configured_modes: dict[str, Any],
) -> tuple[list[str], list[str]]:
    """Return active feature IDs and configuration errors."""
    names = {Path(path).name for path in files}
    suffixes = {Path(path).suffix for path in files}
    configured: dict[str, str] = {}
    errors: list[str] = []

    for feature_id in features:
        mode = configured_modes.get(feature_id, "auto")

        if isinstance(mode, bool):
            mode = "true" if mode else "false"

        if mode not in {"auto", "true", "false"}:
            errors.append(f"features.{feature_id}: expected auto, true or false")

            mode = "auto"

        configured[feature_id] = str(mode)

    active: set[str] = set()

    for feature_id, feature in features.items():
        if feature.always:
            active.add(feature_id)
            continue

        mode = configured.get(feature_id, "auto")
        detected = bool(
            names & set(feature.detect_names)
            or suffixes & set(feature.detect_suffixes)
            or any(
                fnmatch.fnmatch(path, pattern)
                or fnmatch.fnmatch(Path(path).name, pattern)
                for pattern in feature.detect_globs
                for path in files
            )
        )

        if mode == "true" or (mode == "auto" and detected):
            active.add(feature_id)

    changed = True

    while changed:
        changed = False

        for feature_id in list(active):
            feature = features.get(feature_id)

            if feature is None:
                continue

            for dependency in feature.requires:
                if dependency not in features:
                    errors.append(
                        f"features.{feature_id}: unknown required feature {dependency}"
                    )
                    continue

                if configured.get(dependency) == "false":
                    errors.append(
                        f"features.{feature_id}: requires disabled feature {dependency}"
                    )
                    continue

                if dependency not in active:
                    active.add(dependency)

                    changed = True

    return sorted(active), errors


def validate_overrides(
    overrides: dict[str, Any],
    schema: dict[str, Any],
    features: dict[str, Feature],
) -> list[str]:
    """Validate override keys, types and severity values against the schema."""
    errors: list[str] = []
    array_fields: dict[str, set[str]] = {}
    optional_paths: set[str] = set()

    for feature in features.values():
        array_fields.update(feature.array_table_fields)
        optional_paths.update(feature.optional_settings)

    local_path = "checks.local_checks"
    array_fields[local_path] = LOCAL_CHECK_FIELDS

    known_features = set(features)

    def check_severity(value: Any, path: str) -> None:
        if value not in {*SEVERITIES, "error"}:
            errors.append(f"{path}: expected suggestion, warning or critical")

    def walk(value: Any, allowed: Any, prefix: str) -> None:
        if isinstance(value, dict):
            if not isinstance(allowed, dict):
                errors.append(f"{prefix or '<root>'}: expected a scalar or array")

                return

            for key, item in value.items():
                path = f"{prefix}.{key}" if prefix else key

                if path == "features":
                    if not isinstance(item, dict):
                        errors.append("features: expected a table")
                        continue

                    for feature_id in item:
                        if feature_id not in known_features:
                            errors.append(f"features.{feature_id}: unknown feature")

                    continue

                if path == "checks.severity" or prefix.startswith("checks.severity."):
                    if isinstance(item, dict):
                        walk(item, allowed.get(key, {}), path)
                    else:
                        check_severity(item, path)

                    continue

                if path in optional_paths:
                    if isinstance(item, dict):
                        errors.append(f"{path}: expected a scalar or array")

                    continue

                if path in array_fields:
                    if not isinstance(item, list):
                        errors.append(f"{path}: expected an array of tables")
                        continue

                    for index, entry in enumerate(item):
                        if not isinstance(entry, dict):
                            errors.append(f"{path}[{index}]: expected a table")
                            continue

                        for entry_key in entry:
                            if entry_key not in array_fields[path]:
                                errors.append(
                                    f"{path}[{index}].{entry_key}: unknown setting"
                                )

                        if "severity" in entry:
                            check_severity(
                                entry["severity"], f"{path}[{index}].severity"
                            )

                    continue

                if key not in allowed:
                    errors.append(f"{path}: unknown setting")
                    continue

                walk(item, allowed[key], path)

            return

        if isinstance(allowed, dict):
            errors.append(f"{prefix}: expected a table")

            return

        if isinstance(allowed, list) and not isinstance(value, list):
            errors.append(f"{prefix}: expected an array")

    walk(overrides, schema, "")

    return errors


def effective_config(
    root: Path,
    features_dir: Path | None = None,
    staged: bool = False,
) -> tuple[dict[str, Any], dict[str, Any], dict[str, Feature], list[str], list[str]]:
    """Return effective config, raw overrides, features, active IDs and errors."""
    features = load_features(features_dir)
    base = load_toml(DATA_DIR / "base.toml")
    overrides = load_toml(root / DEFAULT_CONFIG_PATH)
    errors: list[str] = []

    if not (root / DEFAULT_CONFIG_PATH).exists():
        errors.append(".keel/config.toml: missing; run keel init")

    schema = base

    for feature in features.values():
        schema = deep_merge(schema, feature.settings)

    errors.extend(validate_overrides(overrides, schema, features))

    modes = deep_merge(base.get("features", {}), overrides.get("features", {}))
    files = list_files(root, staged=staged)
    active, detection_errors = detect_active_features(files, features, modes)

    errors.extend(detection_errors)

    config = deep_merge(base, {})

    for feature_id in active:
        config = deep_merge(config, features[feature_id].settings)

    config = deep_merge(config, overrides)

    normalize_config_severities(config)

    return config, overrides, features, active, errors


def normalize_config_severities(config: dict[str, Any]) -> None:
    """Normalize error aliases to critical throughout a configuration mapping."""

    def normalize_severity_table(table: Any) -> None:
        if not isinstance(table, dict):
            return

        if "error" in table:
            table["critical"] = table.pop("error")

        for key, value in list(table.items()):
            if isinstance(value, str):
                table[key] = normalize_severity(value)
            elif isinstance(value, dict):
                normalize_severity_table(value)

    normalize_severity_table(config.get("checks", {}).get("severity", {}))

    for entry in config.get("checks", {}).get("local_checks", []):
        if isinstance(entry, dict) and isinstance(entry.get("severity"), str):
            entry["severity"] = normalize_severity(entry["severity"])


def get_path(config: dict[str, Any], dotted: str) -> Any:
    """Read one dotted setting path, returning None when absent."""
    current: Any = config

    for part in dotted.split("."):
        if not isinstance(current, dict) or part not in current:
            return None

        current = current[part]

    return current


def missing_required_settings(
    config: dict[str, Any], active: list[str], features: dict[str, Feature]
) -> list[tuple[str, str]]:
    """Return (feature, setting) pairs whose required settings are unset."""
    missing = []

    for feature_id in active:
        feature = features.get(feature_id)

        if feature is None:
            continue

        for setting in feature.required_settings:
            value = get_path(config, setting)

            if value is None or value == "" or value == []:
                missing.append((feature_id, setting))

    return missing


def severity_for(config: dict[str, Any], namespace: str, check: str) -> str:
    """Resolve a check severity using global and feature inheritance."""
    table = config.get("checks", {}).get("severity", {})
    namespace_table = table.get(namespace, {}) if isinstance(table, dict) else {}

    if isinstance(namespace_table, dict):
        value = namespace_table.get(check)

        if isinstance(value, str):
            return normalize_severity(value)

        value = namespace_table.get("default")

        if isinstance(value, str):
            return normalize_severity(value)

    if isinstance(table, dict):
        value = table.get(check)

        if isinstance(value, str):
            return normalize_severity(value)

        value = table.get("default")

        if isinstance(value, str):
            return normalize_severity(value)

    return "critical"


def normalize_severity(value: str) -> str:
    """Normalize the error compatibility alias to critical."""
    if value == "error":
        return "critical"

    return value
