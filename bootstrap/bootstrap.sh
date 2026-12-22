#!/usr/bin/env sh
set -eu

if [ "$#" -lt 1 ]; then
    echo "usage: bootstrap.sh <preset> [--path PATH] [--url URL]" >&2
    exit 2
fi

preset=$1
shift
submodule_path=docs/repo-kit
url=https://github.com/harzowl/repo-kit.git

while [ "$#" -gt 0 ]; do
    case "$1" in
        --path)
            shift
            if [ "$#" -eq 0 ]; then
                echo "bootstrap.sh: --path needs a value" >&2
                exit 2
            fi
            submodule_path=$1
            shift
            ;;
        --url)
            shift
            if [ "$#" -eq 0 ]; then
                echo "bootstrap.sh: --url needs a value" >&2
                exit 2
            fi
            url=$1
            shift
            ;;
        *)
            echo "usage: bootstrap.sh <preset> [--path PATH] [--url URL]" >&2
            exit 2
            ;;
    esac
done

script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
repo_root=$(CDPATH='' cd -- "$script_dir/.." && pwd)
preset_dir="$repo_root/presets/$preset"

if [ ! -d "$preset_dir" ]; then
    echo "bootstrap.sh: unknown preset '$preset'" >&2
    exit 1
fi

target=$(git rev-parse --show-toplevel)
cd "$target"
repo_owned_tmp=$(mktemp)

if [ -e "$submodule_path/.git" ] || [ -f "$submodule_path/.git" ]; then
    git submodule update --init --recursive "$submodule_path"
else
    if [ -e "$submodule_path" ]; then
        echo "bootstrap.sh: $submodule_path exists but is not a submodule" >&2
        exit 1
    fi
    git submodule add -b main "$url" "$submodule_path"
    git config -f .gitmodules "submodule.$submodule_path.branch" main
fi

rev=$(git -C "$submodule_path" rev-parse HEAD)
section_tmp=$(mktemp)
trap 'rm -f "$section_tmp" "$repo_owned_tmp"' EXIT HUP INT TERM

sed "s|{{REPO_KIT_REF}}|$rev|g; s|{{REPO_KIT_PATH}}|$submodule_path|g" \
    "$preset_dir/AGENTS.section.md" >"$section_tmp"
python3 "$script_dir/merge_agents.py" "$target/AGENTS.md" "$section_tmp"

languages=$(python3 "$script_dir/detect_languages.py" "$target")

copy_template() {
    source=$1
    rel=$2
    dest="$target/$rel"

    if [ -e "$dest" ]; then
        echo "skip existing $rel"
        echo "$rel" >>"$repo_owned_tmp"
        return 0
    fi

    mkdir -p "$(dirname -- "$dest")"
    if [ "$rel" = "flake.nix" ]; then
        # shellcheck disable=SC2086
        python3 "$script_dir/render_flake.py" "$source" "$dest" $languages
    elif [ "$rel" = ".opencode/opencode.json" ]; then
        python3 "$script_dir/render_opencode.py" "$source" "$dest" "$submodule_path"
    else
        sed "s|{{REPO_KIT_REF}}|$rev|g; s|{{REPO_KIT_PATH}}|$submodule_path|g" \
            "$source" >"$dest"
    fi
    if [ -x "$source" ]; then
        chmod +x "$dest"
    fi
    echo "$rel" >>"$repo_owned_tmp"
    echo "created $rel"
}

if [ -d "$preset_dir/templates" ]; then
    (
        cd "$preset_dir/templates"
        find . -path './rust' -prune -o -type f -print
    ) | while IFS= read -r rel; do
        rel=${rel#./}
        copy_template "$preset_dir/templates/$rel" "$rel"
    done

    case " $languages " in
        *" rust "*)
            (
                cd "$preset_dir/templates/rust"
                find . -type f -print
            ) | while IFS= read -r rel; do
                rel=${rel#./}
                copy_template "$preset_dir/templates/rust/$rel" "$rel"
            done
            ;;
    esac
fi

for source in "$repo_root/helpers/shell/hooks"/*; do
    [ -f "$source" ] || continue
    dest="$target/.githooks/$(basename -- "$source")"
    if [ -e "$dest" ]; then
        echo "skip existing .githooks/$(basename -- "$source")"
        echo ".githooks/$(basename -- "$source")" >>"$repo_owned_tmp"
        continue
    fi
    mkdir -p "$target/.githooks"
    sed "s|{{REPO_KIT_REF}}|$rev|g; s|{{REPO_KIT_PATH}}|$submodule_path|g" \
        "$source" >"$dest"
    if [ -x "$source" ]; then
        chmod +x "$dest"
    fi
    echo ".githooks/$(basename -- "$source")" >>"$repo_owned_tmp"
    echo "created .githooks/$(basename -- "$source")"
done

for source in "$repo_root/ci/github/ISSUE_TEMPLATE"/*; do
    [ -f "$source" ] || continue
    dest="$target/.github/ISSUE_TEMPLATE/$(basename -- "$source")"
    if [ -e "$dest" ]; then
        echo "skip existing .github/ISSUE_TEMPLATE/$(basename -- "$source")"
        echo ".github/ISSUE_TEMPLATE/$(basename -- "$source")" >>"$repo_owned_tmp"
        continue
    fi
    mkdir -p "$target/.github/ISSUE_TEMPLATE"
    cp "$source" "$dest"
    echo ".github/ISSUE_TEMPLATE/$(basename -- "$source")" >>"$repo_owned_tmp"
    echo "created .github/ISSUE_TEMPLATE/$(basename -- "$source")"
done

if [ ! -e "$target/.github/PULL_REQUEST_TEMPLATE.md" ]; then
    mkdir -p "$target/.github"
    cp "$repo_root/ci/github/PULL_REQUEST_TEMPLATE.md" "$target/.github/PULL_REQUEST_TEMPLATE.md"
    echo ".github/PULL_REQUEST_TEMPLATE.md" >>"$repo_owned_tmp"
    echo "created .github/PULL_REQUEST_TEMPLATE.md"
else
    echo ".github/PULL_REQUEST_TEMPLATE.md" >>"$repo_owned_tmp"
fi

current_hooks=$(git config --get core.hooksPath || true)
if [ "$current_hooks" != ".githooks" ]; then
    if [ -z "$current_hooks" ]; then
        git config core.hooksPath .githooks
        echo "set core.hooksPath to .githooks"
    else
        echo "note: core.hooksPath is '$current_hooks'; leaving it unchanged" >&2
    fi
fi

if [ ! -f "$target/.repo-kit.toml" ]; then
    python3 "$submodule_path/helpers/python/template_sync.py" init \
        --root "$target" \
        --preset "$preset" \
        --submodule "$submodule_path" \
        --revision "$rev" \
        --languages "$languages" \
        --repo-owned-file "$repo_owned_tmp"
    echo "created .repo-kit.toml"
else
    python3 "$submodule_path/helpers/python/template_sync.py" sync --root "$target"
fi

echo "repo-kit bootstrap complete for preset '$preset' at $rev"
echo "review and commit the new files and submodule pointer"
