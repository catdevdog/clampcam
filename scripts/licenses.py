#!/usr/bin/env python3
"""배포하는 파일에 들어간 오픈소스 라이브러리의 이름과 라이선스 전문을 모음.

준비: cargo fetch, app에서 npm ci, android에서 한 번 이상 빌드
사용: scripts/licenses.py 저장할파일
"""

import json
import re
import subprocess
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NAMES = re.compile(r"(licen[sc]e|copying|notice|copyright|unlicense)", re.I)


def texts(folder: Path) -> list[str]:
    files = sorted(f for f in folder.iterdir() if f.is_file() and NAMES.match(f.name) and f.suffix != ".rs")
    return [f.read_text(encoding="utf-8", errors="replace").strip() for f in files]


def rust() -> list[tuple[str, str, list[str]]]:
    """Windows용 실행 파일과 DLL에 들어가는 것만. 빌드할 때만 쓰는 것은 뺌."""
    command = ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", "x86_64-pc-windows-msvc"]
    data = json.loads(subprocess.run(command, cwd=ROOT, capture_output=True, check=True).stdout)
    packages = {p["id"]: p for p in data["packages"]}
    nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
    seen, todo = set(), list(data["workspace_members"])
    while todo:
        # 매크로는 컴파일할 때만 실행됨.
        if (one := todo.pop()) in seen or any("proc-macro" in t["kind"] for t in packages[one]["targets"]):
            continue
        seen.add(one)
        todo += [d["pkg"] for d in nodes[one]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    out = []
    for p in (packages[i] for i in seen if packages[i]["source"]):
        found = texts(Path(p["manifest_path"]).parent)
        license_ = p["license"] or "?"
        if not found:
            license_ += f" (저작자: {', '.join(p['authors']) or '적혀 있지 않음'}, {p['repository']})"
        # MPL은 소스를 받을 수 있는 곳을 알려야 함.
        if "MPL" in license_:
            license_ += f" (소스: https://crates.io/crates/{p['name']}/{p['version']})"
        out.append((f"{p['name']} {p['version']}", license_, found))
    return out


def javascript() -> list[tuple[str, str, list[str]]]:
    out = []
    # vite build --sourcemap으로 확인한, 묶음에 실제로 들어가는 패키지.
    for name in ("@tauri-apps/api", "svelte"):
        folder = ROOT / "app/node_modules" / name
        about = json.loads((folder / "package.json").read_text(encoding="utf-8"))
        out.append((f"{name} {about['version']}", about["license"], texts(folder)))
    return out


def pom_licenses(cache: Path, group: str, name: str, version: str) -> list[str]:
    """적혀 있지 않으면 상위 POM에서 찾음."""
    for pom in (cache / group / name / version).glob("*/*.pom"):
        root = ET.parse(pom).getroot()
        if found := [e.text.strip() for e in root.iterfind("./{*}licenses/{*}license/{*}name")]:
            return found
        if (parent := root.find("./{*}parent")) is not None:
            return pom_licenses(cache, *(parent.find(f"./{{*}}{k}").text for k in ("groupId", "artifactId", "version")))
    return []


def android() -> list[tuple[str, str, list[str]]]:
    command = ["./gradlew", "-q", ":app:dependencies", "--configuration", "releaseRuntimeClasspath"]
    tree = subprocess.run(command, cwd=ROOT / "android", capture_output=True, encoding="utf-8", check=True).stdout
    cache = Path.home() / ".gradle/caches/modules-2/files-2.1"
    out = {}
    for group, name, asked, chosen in re.findall(r"--- ([\w.-]+):([\w.-]+)(?::([\w.-]+))?(?: -> ([\w.-]+))?", tree):
        version = chosen or asked
        out[f"{group}:{name} {version}"] = " OR ".join(pom_licenses(cache, group, name, version)) or "?"
    apache = (ROOT / "LICENSE").read_text(encoding="utf-8").strip()
    return [(name, license_, [apache] if "Apache" in license_ else []) for name, license_ in out.items()]


def main() -> None:
    # webview2-com-sys가 실행 파일에 넣는 Microsoft의 라이브러리. 라이선스는 NuGet의 Microsoft.Web.WebView2에서 받음.
    loader = (ROOT / "scripts/webview2-license.txt").read_text(encoding="utf-8").strip()
    parts = [("PC: Microsoft", [("WebView2Loader", "BSD-3-Clause", [loader])]), ("PC: Rust", rust()), ("PC: JavaScript", javascript())]
    parts += [("Android", android())]
    lines = ["Clampcam에 들어간 오픈소스 라이브러리", "Open source libraries included in Clampcam"]
    # 같은 전문은 한 번만 싣고 번호로 가리킴.
    bodies: dict[str, int] = {}
    for title, items in parts:
        lines += ["", f"== {title} ==", ""]
        for name, license_, found in sorted(items):
            numbers = [bodies.setdefault(text, len(bodies) + 1) for text in found]
            lines.append(f"{name}: {license_}" + (f" {numbers}" if numbers else ""))
        missing = [name for name, license_, found in items if license_ == "?"]
        if missing:
            sys.exit(f"라이선스를 찾지 못함: {missing}")
    for text, number in bodies.items():
        lines += ["", "=" * 80, f"[{number}]", "", text]
    Path(sys.argv[1]).write_text("\n".join(lines) + "\n", encoding="utf-8")
    print({title: len(items) for title, items in parts}, f"전문 {len(bodies)}개")


if __name__ == "__main__":
    main()
