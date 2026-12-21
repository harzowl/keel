#!/usr/bin/env python3
"""Create managed template manifests and synchronize consumer repositories."""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import re
import subprocess
import sys
import tempfile
import tomllib
from dataclasses import dataclass, field
from pathlib import Path

MANIFEST_NAME = ".repo-kit.toml"
WORKFLOW_PATTERN = re.compile(
    r"(harzowl/(?:repo-kit|agent-rules)/\.github/workflows/[^@\s]+)@[0-9a-f]{40}"
)
DEFAULT_LOCAL_HOOKS = (".repo-kit/checks.d",)


@dataclass
class Manifest:
    """Consumer repository template-sync configuration."""

    preset: str
    submodule_path: str = "docs/repo-kit"
    synced_ref: str | None = None
    languages: list[str] = field(default_factory=list)
    managed: list[str] = field(default_factory=list)
    repo_owned: list[str] = field(default_factory=list)
    local_hooks: list[str] = field(default_factory=list)

    def __post_init__(self) -> None:
        """Apply defaults for optional lists."""
        if not self.local_hooks:
            self.local_hooks = list(DEFAULT_LOCAL_HOOKS)


def _toml_string(value: str) -> str:
    """Render one string as a TOML basic string."""
    return json.dumps(value)


def load_manifest(root: Path) -> Manifest | None:
    """Load `.repo-kit.toml` from a consumer root when present."""
    path = root / MANIFEST_NAME

    if not path.exists():
        return None

    data = tomllib.loads(path.read_text(encoding="utf-8"))

    return Manifest(
        preset=str(data["preset"]),
        submodule_path=str(data.get("submodule_path", "docs/repo-kit")),
        synced_ref=data.get("synced_ref"),
        languages=[str(item) for item in data.get("languages", [])],
        managed=[str(item) for item in data.get("managed", [])],
        repo_owned=[str(item) for item in data.get("repo_owned", [])],
        local_hooks=[
            str(item) for item in data.get("local_hooks", DEFAULT_LOCAL_HOOKS)
        ],
    )


def write_manifest(root: Path, manifest: Manifest) -> None:
    """Write the manifest in deterministic TOML order."""
    lines = [
        f"preset = {_toml_string(manifest.preset)}",
        f"submodule_path = {_toml_string(manifest.submodule_path)}",
    ]

    if manifest.synced_ref:
        lines.append(f"synced_ref = {_toml_string(manifest.synced_ref)}")

    for key, value in (
        ("languages", manifest.languages),
        ("managed", manifest.managed),
        ("repo_owned", manifest.repo_owned),
        ("local_hooks", manifest.local_hooks),
    ):
        rendered = ", ".join(_toml_string(item) for item in value)
        inline = f"{key} = [{rendered}]"

        if len(inline) <= 80:
            lines.append(inline)
        else:
            lines.append(f"{key} = [")
            lines.extend(f"  {_toml_string(item)}," for item in value)
            lines.append("]")

    (root / MANIFEST_NAME).write_text("\n".join(lines) + "\n", encoding="utf-8")


_GIT_ENVIRONMENT_KEYS = (
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_PREFIX",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
)


def _git_environment() -> dict[str, str]:
    """Return a clean environment for git commands outside hook context."""

    environment = os.environ.copy()

    for key in _GIT_ENVIRONMENT_KEYS:
        environment.pop(key, None)

    return environment


def _git_show(kit_root: Path, revision: str, path: str) -> str | None:
    """Read one tracked template file at a git revision."""
    result = subprocess.run(
        ["git", "-C", str(kit_root), "show", f"{revision}:{path}"],
        text=True,
        capture_output=True,
        check=False,
        env=_git_environment(),
    )

    if result.returncode != 0:
        return None

    return result.stdout


def _template_source(preset: str, rel: str) -> list[str]:
    """Return candidate source paths inside repo-kit for one managed file."""
    if rel.startswith(".githooks/"):
        name = Path(rel).name

        return [f"helpers/shell/hooks/{name}"]

    if rel.startswith(".github/ISSUE_TEMPLATE/"):
        name = Path(rel).name

        return [f"ci/github/ISSUE_TEMPLATE/{name}"]

    if rel == ".github/PULL_REQUEST_TEMPLATE.md":
        return ["ci/github/PULL_REQUEST_TEMPLATE.md"]

    return [
        f"presets/{preset}/templates/{rel}",
        f"presets/{preset}/templates/rust/{rel}",
    ]


def _load_render_flake(kit_root: Path):
    """Import the shared flake renderer from a repo-kit checkout."""
    path = kit_root / "bootstrap" / "render_flake.py"

    if not path.exists():
        return None

    spec = importlib.util.spec_from_file_location("repo_render_flake", path)

    if spec is None or spec.loader is None:
        return None

    module = importlib.util.module_from_spec(spec)

    spec.loader.exec_module(module)

    return module


def render_template(
    kit_root: Path,
    preset: str,
    rel: str,
    revision: str,
    submodule_path: str,
    languages: list[str],
) -> str:
    """Render one managed file from a template at a repo-kit revision."""
    text = None

    for source in _template_source(preset, rel):
        text = _git_show(kit_root, revision, source)

        if text is not None:
            break

    if text is None:
        raise FileNotFoundError(f"template for {rel} not found at {revision}")

    if rel == "flake.nix":
        renderer = _load_render_flake(kit_root)

        if renderer is not None:
            text = renderer.render(text, set(languages))

    return text.replace("{{REPO_KIT_REF}}", revision).replace(
        "{{REPO_KIT_PATH}}", submodule_path
    )


def render_agents_block(
    kit_root: Path,
    preset: str,
    revision: str,
    submodule_path: str,
) -> str:
    """Render the managed AGENTS.md block from the preset section."""
    source = f"presets/{preset}/AGENTS.section.md"
    text = _git_show(kit_root, revision, source)

    if text is None:
        raise FileNotFoundError(f"AGENTS section for {preset} not found at {revision}")

    return text.replace("{{REPO_KIT_REF}}", revision).replace(
        "{{REPO_KIT_PATH}}", submodule_path
    )


START = "<!-- repo-kit:start -->"
END = "<!-- repo-kit:end -->"


def merge_agents_text(current: str | None, block: str) -> str:
    """Return AGENTS.md text with the managed block replaced."""
    block = block.strip()

    if current is None:
        return "# Agent entry point\n\n" + block + "\n"

    if START in current and END in current:
        before = current.split(START, 1)[0]
        after = current.split(END, 1)[1]

        return before + block + after

    return current.rstrip("\n") + "\n\n" + block + "\n"


def expected_agents(
    kit_root: Path,
    root: Path,
    manifest: Manifest,
    revision: str,
) -> tuple[str, str | None]:
    """Return the expected AGENTS.md text and current text when present."""
    target = root / "AGENTS.md"
    current = target.read_text(encoding="utf-8") if target.exists() else None
    block = render_agents_block(
        kit_root, manifest.preset, revision, manifest.submodule_path
    )

    return merge_agents_text(current, block), current


def rewrite_workflow_refs(root: Path, revision: str) -> list[str]:
    """Rewrite shared workflow pins to `revision` and return changed paths."""
    changed = []
    workflows = root / ".github" / "workflows"

    if not workflows.is_dir():
        return changed

    for path in sorted(workflows.iterdir()):
        if path.suffix not in (".yml", ".yaml") or not path.is_file():
            continue

        text = path.read_text(encoding="utf-8")
        updated = WORKFLOW_PATTERN.sub(rf"\1@{revision}", text)

        if updated != text:
            path.write_text(updated, encoding="utf-8")
            changed.append(path.relative_to(root).as_posix())

    return changed


def workflow_drift(root: Path, revision: str) -> list[str]:
    """Return workflow files whose shared refs differ from `revision`."""
    workflows = root / ".github" / "workflows"

    if not workflows.is_dir():
        return []

    drift = []

    for path in sorted(workflows.iterdir()):
        if path.suffix not in (".yml", ".yaml") or not path.is_file():
            continue

        text = path.read_text(encoding="utf-8")

        if any(
            match.group(0).rsplit("@", 1)[1] != revision
            for match in WORKFLOW_PATTERN.finditer(text)
        ):
            drift.append(path.relative_to(root).as_posix())

    return drift


def _stage(root: Path, relative: str) -> None:
    """Stage one changed path in a consumer git repository."""
    subprocess.run(
        ["git", "-C", str(root), "add", "--", relative],
        capture_output=True,
        check=False,
        env=_git_environment(),
    )


def _merge(root: Path, old: str, current: str, new: str) -> tuple[int, str]:
    """Run a three-way merge with `git merge-file` and return code and text."""
    with tempfile.TemporaryDirectory() as directory:
        temp_root = Path(directory)
        ours = temp_root / "current"
        base = temp_root / "base"
        theirs = temp_root / "new"

        ours.write_text(current, encoding="utf-8")
        base.write_text(old, encoding="utf-8")
        theirs.write_text(new, encoding="utf-8")

        result = subprocess.run(
            [
                "git",
                "merge-file",
                "-p",
                "-L",
                "current",
                "-L",
                "base",
                "-L",
                "template",
                str(ours),
                str(base),
                str(theirs),
            ],
            text=True,
            capture_output=True,
            check=False,
            env=_git_environment(),
        )

    return result.returncode, result.stdout


@dataclass
class SyncResult:
    """Outcome of one sync or check run."""

    updated: list[str] = field(default_factory=list)
    created: list[str] = field(default_factory=list)
    kept: list[str] = field(default_factory=list)
    conflicted: list[str] = field(default_factory=list)
    drift: list[str] = field(default_factory=list)


def sync_repository(kit_root: Path, root: Path, check: bool = False) -> SyncResult:
    """Synchronize managed templates or report drift in check mode."""
    manifest = load_manifest(root)

    if manifest is None:
        raise RuntimeError(f"no {MANIFEST_NAME}; run bootstrap to create the manifest")

    submodule = root / manifest.submodule_path

    if not submodule.exists():
        raise RuntimeError(f"submodule {manifest.submodule_path} is missing")

    new_rev = subprocess.run(
        ["git", "-C", str(submodule), "rev-parse", "HEAD"],
        text=True,
        capture_output=True,
        check=True,
        env=_git_environment(),
    ).stdout.strip()
    old_rev = manifest.synced_ref or new_rev
    result = SyncResult()

    for rel in sorted(manifest.managed):
        destination = root / rel
        current = (
            destination.read_text(encoding="utf-8") if destination.exists() else None
        )
        new_text = render_template(
            kit_root,
            manifest.preset,
            rel,
            new_rev,
            manifest.submodule_path,
            manifest.languages,
        )

        try:
            old_text = render_template(
                kit_root,
                manifest.preset,
                rel,
                old_rev,
                manifest.submodule_path,
                manifest.languages,
            )
        except FileNotFoundError:
            old_text = None

        if check:
            if current is None or current != new_text:
                result.drift.append(rel)

            continue

        if current is None:
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_text(new_text, encoding="utf-8")
            _stage(root, rel)
            result.created.append(rel)
        elif old_text is None:
            result.kept.append(rel)
        elif current == old_text:
            if new_text != current:
                destination.write_text(new_text, encoding="utf-8")
                _stage(root, rel)
                result.updated.append(rel)
            else:
                result.kept.append(rel)
        elif old_text == new_text:
            result.kept.append(rel)
        else:
            code, merged = _merge(root, old_text, current, new_text)

            if code == 0:
                destination.write_text(merged, encoding="utf-8")
                _stage(root, rel)
                result.updated.append(rel)
            else:
                destination.write_text(merged, encoding="utf-8")
                result.conflicted.append(rel)

    agents_text, agents_current = expected_agents(kit_root, root, manifest, new_rev)

    if check:
        if agents_current is None or agents_text != agents_current:
            result.drift.append("AGENTS.md")
    elif agents_text != agents_current:
        (root / "AGENTS.md").write_text(agents_text, encoding="utf-8")
        _stage(root, "AGENTS.md")
        result.updated.append("AGENTS.md")
    else:
        result.kept.append("AGENTS.md")

    changed_workflows = rewrite_workflow_refs(root, new_rev) if not check else []

    for rel in changed_workflows:
        _stage(root, rel)

    if check:
        for rel in workflow_drift(root, new_rev):
            if rel not in result.drift and rel not in manifest.managed:
                result.drift.append(rel)
    else:
        result.updated.extend(changed_workflows)

        if not result.conflicted and manifest.synced_ref != new_rev:
            manifest.synced_ref = new_rev

            write_manifest(root, manifest)
            _stage(root, MANIFEST_NAME)

    return result


def _read_lines(path: str | None) -> list[str]:
    """Read non-empty lines from an optional file argument."""
    if not path:
        return []

    return [
        line.strip()
        for line in Path(path).read_text(encoding="utf-8").splitlines()
        if line.strip()
    ]


def init_manifest(args: argparse.Namespace) -> Manifest:
    """Create or update the consumer manifest for bootstrap."""
    managed = list(args.managed) + _read_lines(args.managed_file)
    repo_owned = list(args.repo_owned) + _read_lines(args.repo_owned_file)
    unique_managed = sorted(
        {item for item in managed if item and item not in repo_owned}
    )
    manifest = Manifest(
        preset=args.preset,
        submodule_path=args.submodule,
        synced_ref=args.revision or None,
        languages=[
            language
            for item in args.languages
            for language in item.replace(",", " ").split()
        ],
        managed=unique_managed,
        repo_owned=sorted(set(repo_owned)),
        local_hooks=list(args.local_hook) or list(DEFAULT_LOCAL_HOOKS),
    )

    write_manifest(Path(args.root), manifest)

    return manifest


def _report(result: SyncResult, check: bool) -> int:
    """Print a sync report and return a command exit code."""
    if check:
        if not result.drift:
            print("repo-kit sync: clean")

            return 0

        for path in sorted(set(result.drift)):
            print(f"drift {path}")

        return 1

    for path in result.created:
        print(f"created {path}")

    for path in result.updated:
        print(f"updated {path}")

    for path in result.kept:
        print(f"kept {path}")

    for path in result.conflicted:
        print(f"conflicted {path}")

    return 1 if result.conflicted else 0


def main(argv: list[str] | None = None) -> int:
    """Run manifest initialization or template synchronization."""
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)
    sync_parser = subparsers.add_parser("sync", help="synchronize managed templates")

    sync_parser.add_argument("--root", type=Path, default=Path("."))
    sync_parser.add_argument("--kit-root", type=Path, default=None)
    sync_parser.add_argument("--check", action="store_true")

    init_parser = subparsers.add_parser("init", help="create a consumer manifest")

    init_parser.add_argument("--root", type=Path, default=Path("."))
    init_parser.add_argument("--preset", required=True)
    init_parser.add_argument("--submodule", default="docs/repo-kit")
    init_parser.add_argument("--revision", default=None)
    init_parser.add_argument("--languages", action="append", default=[])
    init_parser.add_argument("--managed", action="append", default=[])
    init_parser.add_argument("--managed-file", default=None)
    init_parser.add_argument("--repo-owned", action="append", default=[])
    init_parser.add_argument("--repo-owned-file", default=None)
    init_parser.add_argument("--local-hook", action="append", default=[])

    args = parser.parse_args(argv)

    if args.command == "init":
        manifest = init_manifest(args)

        print(
            f"wrote {MANIFEST_NAME}: {len(manifest.managed)} managed, "
            f"{len(manifest.repo_owned)} repo-owned"
        )

        return 0

    kit_root = (args.kit_root or Path(__file__).resolve().parents[2]).resolve()

    try:
        result = sync_repository(kit_root, args.root.resolve(), check=args.check)
    except (RuntimeError, FileNotFoundError) as error:
        print(f"repo-kit: {error}", file=sys.stderr)

        return 2

    return _report(result, args.check)


if __name__ == "__main__":
    raise SystemExit(main())
