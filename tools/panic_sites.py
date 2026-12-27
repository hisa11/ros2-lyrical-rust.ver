#!/usr/bin/env python3
"""配布用 .so の逆アセンブルから、panic / abort に届く呼び出しをRust側のソースの行で列挙する。

panic は `extern "C-unwind"` を通って C / C++ の呼び出し側へ抜け、そこで必ずプロセスを終わらせる。
ここに残った行に実行が届くと落ちる。
次の2つは数えない。どちらもコンパイラが必ず置くもので、例外の後片付け中にさらに例外が出たとき
（C++ の std::terminate と同じ場面）と、`fork` や読み込み時の関数から例外が出たときだけ届く:
panic_in_cleanup, panic_cannot_unwind
使い方: tools/panic_sites.py [--check] target/overlay/lib/*.so
--check は tools/panic_sites.txt に無い場所があれば失敗する。
"""
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FATAL = re.compile(
    r"core::panicking|::(unwrap_failed|expect_failed|slice_error_fail\w*|slice_index_fail|panic\w*)$"
    r"|handle_alloc_error|raw_vec::(handle_error|capacity_overflow)|panic_access_error|process::abort|abort_internal"
)
COMPILER_GUARD = re.compile(r"::panic_(in_cleanup|cannot_unwind)$")


def sites(library: str) -> dict[str, set[str]]:
    listing = subprocess.run(
        ["objdump", "-d", "-C", "--no-show-raw-insn", library], capture_output=True, text=True, check=True
    ).stdout
    function, calls = "", []
    for line in listing.splitlines():
        if m := re.match(r"^[0-9a-f]+ <(.*)>:$", line):
            function = m[1]
        elif m := re.match(r"^\s*([0-9a-f]+):\s+(?:call|jmp)\s+[0-9a-f]+ <(.*?)(?:\+0x[0-9a-f]+)?>", line):
            target = re.sub(r"::<.*>$", "", m[2])
            if FATAL.search(target) and not FATAL.search(function) and not COMPILER_GUARD.search(target):
                # 戻り番地ではなく、呼び出し命令そのものの位置を引く
                calls.append((m[1], target.split("::")[-1]))
    if not calls:
        return {}
    frames = subprocess.run(
        ["addr2line", "-a", "-i", "-e", library], input="\n".join(a for a, _ in calls),
        capture_output=True, text=True, check=True,
    ).stdout
    found: dict[str, set[str]] = {}
    for (_, kind), block in zip(calls, re.split(r"^0x[0-9a-f]+\n", frames, flags=re.M)[1:]):
        for frame in block.splitlines():
            if m := re.search(r"(crates/[^:]+\.rs):(\d+)", frame):
                found.setdefault(f"{m[1]}:{m[2]}", set()).add(kind)
                break
    return found


def main() -> int:
    check = "--check" in sys.argv
    libraries = [a for a in sys.argv[1:] if not a.startswith("--")]
    reviewed = set()
    if check:
        for line in (ROOT / "tools/panic_sites.txt").read_text().splitlines():
            if line.strip() and not line.startswith("#"):
                reviewed.add(tuple(line.split("  # ")[0].split(" | ")))
    unknown = 0
    for library in libraries:
        for where, kinds in sorted(sites(library).items()):
            path, number = where.split(":")
            source = (ROOT / path).read_text().splitlines()[int(number) - 1].strip()
            known = (path, source) in reviewed
            unknown += not known
            if not (check and known):
                print(f"{where} [{','.join(sorted(kinds))}]\n    {source}")
    if check:
        print(f"panic sites not reviewed: {unknown}")
    return 1 if check and unknown else 0


sys.exit(main())
