#!/usr/bin/env python3
"""C版とRust版のテスト結果（ctest と gtest XML）をテストケース単位で比べる。"""
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path


def cases(directory: Path) -> dict[str, tuple[str, str]]:
    out: dict[str, tuple[str, str]] = {}
    for path in sorted(directory.rglob("*.xml")):
        try:
            root = ET.parse(path).getroot()
        except ET.ParseError:
            out[f"{path.stem}::<xml>"] = ("fail", "broken xml")
            continue
        for case in root.iter("testcase"):
            name = f"{path.name.split('.')[0]}::{case.get('classname')}.{case.get('name')}"
            bad = case.findall("failure") + case.findall("error")
            if bad:
                out[name] = ("fail", (bad[0].get("message") or bad[0].text or "")[:600])
            elif case.find("skipped") is not None or case.get("status") == "notrun":
                out[name] = ("skip", "")
            else:
                out[name] = ("pass", "")
    return out


def ctest(log: Path) -> dict[str, tuple[str, str]]:
    # gtest のXMLを出さない素の add_test と、異常終了の検出のために ctest の結果も使う。
    out = {}
    if log.exists():
        for m in re.finditer(r"Test\s+#\d+:\s+(\S+)\s+\.+\s*(\S.*?)\s+[\d.]+ sec", log.read_text()):
            out[f"ctest::{m[1]}"] = ("pass" if m[2] == "Passed" else "fail", m[2])
    return out


def main() -> int:
    base, package = Path(sys.argv[1]), sys.argv[2]
    c, r = ({**cases(base / f"results-{v}"), **ctest(base / f"ctest-{v}.log")} for v in ("c", "rust"))
    known = {}
    for line in Path("tools/known_differences.txt").read_text().splitlines():
        if line.strip() and not line.startswith("#"):
            key, _, why = line.partition("  # ")
            known[key.strip()] = why

    def count(d, s):
        return sum(1 for v in d.values() if v[0] == s)

    for label, d in (("C   ", c), ("Rust", r)):
        print(f"{label}: pass={count(d, 'pass')} fail={count(d, 'fail')} skip={count(d, 'skip')}")
    if not r:
        return 0
    both = sorted(k for k in c if c[k][0] == "fail" and r.get(k, ("",))[0] == "fail")
    if both:
        print(f"-- C版でも落ちる（環境要因）: {len(both)}")
        for k in both:
            print("   ", k)
    regressions = sorted(k for k in c if c[k][0] == "pass" and r.get(k, ("missing", ""))[0] != "pass")
    unexplained = [k for k in regressions if f"{package} {k}" not in known]
    for k in regressions:
        if k not in unexplained:
            print(f"-- 既知の差: {k}: {known[f'{package} {k}']}")
    print(f"== 退行: {len(unexplained)}")
    for k in unexplained:
        state, why = r.get(k, ("missing", ""))
        print(f"   [{state}] {k}\n        {why}")
    return 1 if unexplained else 0


sys.exit(main())
