#!/usr/bin/env python3
"""Prepare a Filide Fluctus Cursor release commit with optional AI-written bilingual changelogs."""

from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import re
import subprocess
import sys
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CARGO_TOML = ROOT / "Cargo.toml"
CARGO_LOCK = ROOT / "Cargo.lock"
PKGBUILD = ROOT / "packaging" / "arch" / "PKGBUILD"
CHANGELOG_EN = ROOT / "CHANGELOG.md"
CHANGELOG_ZH = ROOT / "CHANGELOG.zh-CN.md"

SEMVER_RE = re.compile(r"^(\d+)\.(\d+)\.(\d+)$")
WORKSPACE_VERSION_RE = re.compile(
    r'(\[workspace\.package\][^\[]*?\bversion\s*=\s*")(\d+\.\d+\.\d+)(")',
    re.DOTALL,
)
CONV_RE = re.compile(r"^([a-zA-Z]+)(?:\(([^)]+)\))?(!)?:\s*(.+)$")


def run(cmd: list[str]) -> str:
    res = subprocess.run(cmd, cwd=ROOT, check=True, text=True, capture_output=True)
    return res.stdout.strip()


def read_current_version() -> str:
    text = CARGO_TOML.read_text(encoding="utf-8")
    m = WORKSPACE_VERSION_RE.search(text)
    if not m:
        raise RuntimeError("Could not find [workspace.package] version in Cargo.toml")
    return m.group(2)


def latest_tag() -> str | None:
    try:
        tag = run(["git", "describe", "--tags", "--abbrev=0", "--match", "v*"])
        return tag or None
    except subprocess.CalledProcessError:
        return None


def collect_commits(since_tag: str | None) -> list[dict[str, str]]:
    rev_range = f"{since_tag}..HEAD" if since_tag else "HEAD"
    raw = run(["git", "log", rev_range, "--no-merges", "--pretty=format:%h%x09%s"])
    commits: list[dict[str, str]] = []
    for line in raw.splitlines():
        if "\t" not in line:
            continue
        sha, subject = line.split("\t", 1)
        if subject.startswith("chore(release):"):
            continue
        commits.append({"sha": sha.strip(), "subject": subject.strip()})
    return commits


def bump_semver(current: str, mode: str, commits: list[dict[str, str]]) -> str:
    m = SEMVER_RE.match(current)
    if not m:
        raise ValueError(f"Current version is not X.Y.Z: {current}")
    major, minor, patch = (int(x) for x in m.groups())
    if mode == "auto":
        if any(
            "BREAKING CHANGE" in c["subject"]
            or (CONV_RE.match(c["subject"]) and CONV_RE.match(c["subject"]).group(3))  # type: ignore[union-attr]
            for c in commits
        ):
            mode = "major"
        elif any(c["subject"].startswith("feat") for c in commits):
            mode = "minor"
        else:
            mode = "patch"
    if mode == "major":
        return f"{major + 1}.0.0"
    if mode == "minor":
        return f"{major}.{minor + 1}.0"
    if mode == "patch":
        return f"{major}.{minor}.{patch + 1}"
    raise ValueError(f"Unsupported bump mode: {mode}")


def fallback_changelog(version: str, date_str: str, commits: list[dict[str, str]]) -> tuple[str, str]:
    groups_en: dict[str, list[str]] = {"Added": [], "Fixed": [], "Changed": []}
    groups_zh: dict[str, list[str]] = {"新增": [], "修复": [], "变更": []}

    for c in commits:
        subj = c["subject"]
        m = CONV_RE.match(subj)
        if m:
            ctype, scope, _bang, desc = m.groups()
            prefix = f"**{scope}**: " if scope else ""
            item = f"- {prefix}{desc} (`{c['sha']}`)"
            if ctype == "feat":
                groups_en["Added"].append(item)
                groups_zh["新增"].append(item)
            elif ctype == "fix":
                groups_en["Fixed"].append(item)
                groups_zh["修复"].append(item)
            else:
                groups_en["Changed"].append(item)
                groups_zh["变更"].append(item)
        else:
            item = f"- {subj} (`{c['sha']}`)"
            groups_en["Changed"].append(item)
            groups_zh["变更"].append(item)

    if not any(groups_en.values()):
        groups_en["Changed"].append("- Maintenance and release preparation.")
        groups_zh["变更"].append("- 例行维护与版本发布准备。")

    en_lines = [f"## [{version}] - {date_str}"]
    for title, items in groups_en.items():
        if items:
            en_lines.append("")
            en_lines.append(f"### {title}")
            en_lines.extend(items)

    zh_lines = [f"## [{version}] - {date_str}"]
    for title, items in groups_zh.items():
        if items:
            zh_lines.append("")
            zh_lines.append(f"### {title}")
            zh_lines.extend(items)

    return "\n".join(en_lines) + "\n", "\n".join(zh_lines) + "\n"


def build_prompt(version: str, date_str: str, commits: list[dict[str, str]]) -> str:
    commit_lines = "\n".join(f"- {c['sha']}: {c['subject']}" for c in commits)
    return (
        "You are writing bilingual Keep-a-Changelog release notes for "
        "Filide Fluctus Cursor (a dynamic vector cursor engine in Rust).\n"
        f"Target version: {version}\n"
        f"Release date: {date_str}\n\n"
        "Commits since the previous release:\n"
        f"{commit_lines}\n\n"
        "Requirements:\n"
        "1. Return ONLY a JSON object with exactly two string keys: \"en\" and \"zh\".\n"
        "2. \"en\" starts with `## [" + version + "] - " + date_str + "` and uses English headings "
        "`### Added`, `### Changed`, `### Fixed` (omit empty sections).\n"
        "3. \"zh\" starts with `## [" + version + "] - " + date_str + "` and uses Chinese headings "
        "`### 新增`, `### 变更`, `### 修复` (omit empty sections).\n"
        "4. Group related commits into concise, user-facing bullets with bold short lead-ins "
        "(e.g. `- **Feature name**: ...`). Preserve issue/PR numbers like `(#73)` when present.\n"
        "5. Do not invent features not supported by the commit list.\n"
    )


def parse_ai_json(raw_text: str) -> tuple[str, str]:
    cleaned = raw_text.strip()
    if cleaned.startswith("```"):
        cleaned = re.sub(r"^```(?:json)?\s*", "", cleaned)
        cleaned = re.sub(r"\s*```$", "", cleaned)
    data = json.loads(cleaned)
    en = data["en"].strip() + "\n"
    zh = data["zh"].strip() + "\n"
    if not en.startswith("## [") or not zh.startswith("## ["):
        raise ValueError("AI output did not start with a Keep a Changelog heading")
    return en, zh


def call_gemini(prompt: str) -> tuple[str, str]:
    api_key = os.environ.get("GEMINI_API_KEY", "").strip()
    if not api_key:
        raise RuntimeError("GEMINI_API_KEY is not set")
    model = os.environ.get("GEMINI_MODEL", "gemini-2.5-flash").strip() or "gemini-2.5-flash"
    url = f"https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={api_key}"
    payload = {
        "contents": [{"parts": [{"text": prompt}]}],
        "generationConfig": {
            "temperature": 0.2,
            "responseMimeType": "application/json",
        },
    }
    req = urllib.request.Request(
        url,
        data=json.dumps(payload).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=60) as resp:
        body = json.loads(resp.read().decode("utf-8"))
    text = body["candidates"][0]["content"]["parts"][0]["text"]
    return parse_ai_json(text)


def call_openai_compatible(prompt: str) -> tuple[str, str]:
    api_key = os.environ.get("OPENAI_API_KEY", "").strip()
    if not api_key:
        raise RuntimeError("OPENAI_API_KEY is not set")
    base_url = os.environ.get("OPENAI_BASE_URL", "https://api.openai.com/v1").rstrip("/")
    model = os.environ.get("OPENAI_MODEL", "gpt-4o-mini").strip() or "gpt-4o-mini"
    url = f"{base_url}/chat/completions"
    payload = {
        "model": model,
        "temperature": 0.2,
        "response_format": {"type": "json_object"},
        "messages": [
            {"role": "system", "content": "Output valid JSON with keys 'en' and 'zh' only."},
            {"role": "user", "content": prompt},
        ],
    }
    req = urllib.request.Request(
        url,
        data=json.dumps(payload).encode("utf-8"),
        headers={
            "Content-Type": "application/json",
            "Authorization": f"Bearer {api_key}",
        },
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=60) as resp:
        body = json.loads(resp.read().decode("utf-8"))
    text = body["choices"][0]["message"]["content"]
    return parse_ai_json(text)


def generate_changelog(
    provider: str,
    version: str,
    date_str: str,
    commits: list[dict[str, str]],
) -> tuple[str, str, str]:
    if not commits or provider == "none":
        en, zh = fallback_changelog(version, date_str, commits)
        return en, zh, "fallback"
    prompt = build_prompt(version, date_str, commits)
    try:
        if provider == "gemini":
            en, zh = call_gemini(prompt)
            return en, zh, "gemini"
        if provider == "openai":
            en, zh = call_openai_compatible(prompt)
            return en, zh, "openai"
        raise ValueError(f"Unknown AI provider: {provider}")
    except (urllib.error.URLError, KeyError, IndexError, ValueError, RuntimeError) as exc:
        print(f"warning: AI changelog generation ({provider}) failed ({exc}); using fallback", file=sys.stderr)
        en, zh = fallback_changelog(version, date_str, commits)
        return en, zh, "fallback"


def update_workspace_files(old_ver: str, new_ver: str, en_entry: str, zh_entry: str) -> None:
    # Cargo.toml
    toml_text = CARGO_TOML.read_text(encoding="utf-8")
    new_toml, n = WORKSPACE_VERSION_RE.subn(rf"\g<1>{new_ver}\g<3>", toml_text, count=1)
    if n != 1:
        raise RuntimeError("Failed to update [workspace.package] version in Cargo.toml")
    CARGO_TOML.write_text(new_toml, encoding="utf-8")

    # packaging/arch/PKGBUILD
    if PKGBUILD.exists():
        pkg = PKGBUILD.read_text(encoding="utf-8")
        pkg = re.sub(r"^pkgver=.+$", f"pkgver={new_ver}", pkg, count=1, flags=re.MULTILINE)
        pkg = re.sub(r"^pkgrel=.+$", "pkgrel=1", pkg, count=1, flags=re.MULTILINE)
        PKGBUILD.write_text(pkg, encoding="utf-8")

    # Cargo.lock (only local workspace crates)
    meta = json.loads(run(["cargo", "metadata", "--no-deps", "--format-version", "1"]))
    ws_names = {pkg["name"] for pkg in meta["packages"]}
    lock_text = CARGO_LOCK.read_text(encoding="utf-8")
    blocks = lock_text.split("[[package]]")
    rebuilt = [blocks[0]]
    for block in blocks[1:]:
        m = re.search(r'^name = "([^"]+)"', block, re.MULTILINE)
        if m and m.group(1) in ws_names:
            block = re.sub(
                rf'^version = "{re.escape(old_ver)}"$',
                f'version = "{new_ver}"',
                block,
                count=1,
                flags=re.MULTILINE,
            )
        rebuilt.append(block)
    CARGO_LOCK.write_text("[[package]]".join(rebuilt), encoding="utf-8")

    # CHANGELOG.md & CHANGELOG.zh-CN.md
    for path, entry in ((CHANGELOG_EN, en_entry), (CHANGELOG_ZH, zh_entry)):
        text = path.read_text(encoding="utf-8")
        m = re.search(r"^## \[", text, re.MULTILINE)
        if m:
            updated = text[: m.start()] + entry + "\n" + text[m.start() :]
        else:
            updated = text.rstrip() + "\n\n" + entry
        path.write_text(updated, encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser(description="Prepare a release commit with AI changelog.")
    parser.add_argument("--bump", choices=["auto", "patch", "minor", "major"], default="auto")
    parser.add_argument("--version", dest="explicit_version", default="")
    parser.add_argument("--ai-provider", choices=["gemini", "openai", "none"], default="gemini")
    parser.add_argument("--date", default=dt.date.today().isoformat())
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--github-output", default=os.environ.get("GITHUB_OUTPUT", ""))
    args = parser.parse_args()

    old_ver = read_current_version()
    since = latest_tag()
    commits = collect_commits(since)

    if args.explicit_version.strip():
        new_ver = args.explicit_version.strip().lstrip("v")
        if not SEMVER_RE.match(new_ver):
            raise SystemExit(f"Invalid --version '{args.explicit_version}' (expected X.Y.Z)")
    else:
        new_ver = bump_semver(old_ver, args.bump, commits)

    en_entry, zh_entry, source = generate_changelog(args.ai_provider, new_ver, args.date, commits)

    print(f"Previous tag: {since or '(none)'}")
    print(f"Commits found: {len(commits)}")
    print(f"Version: {old_ver} -> {new_ver} (changelog source: {source})")

    if args.dry_run:
        print("\n--- CHANGELOG.md ---\n" + en_entry)
        print("--- CHANGELOG.zh-CN.md ---\n" + zh_entry)
        return 0

    update_workspace_files(old_ver, new_ver, en_entry, zh_entry)

    if args.github_output:
        with open(args.github_output, "a", encoding="utf-8") as fh:
            fh.write(f"old_version={old_ver}\n")
            fh.write(f"version={new_ver}\n")
            fh.write(f"tag=v{new_ver}\n")
            fh.write(f"changelog_source={source}\n")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
