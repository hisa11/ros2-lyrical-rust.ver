#!/usr/bin/env python3
"""配布用 .so の逆アセンブルから、panic / abort に届く呼び出しをRust側のソースの行で列挙する。

panic は `extern "C-unwind"` を通って C / C++ の呼び出し側へ抜け、そこで必ずプロセスを終わらせる。
ここに残った行に実行が届くと落ちる。
std の関数の中で起きるもの（`Vec::push` の `grow_one` など）は、呼び出しをたどって、それを呼ぶ自分の行を数える。
関数ポインタ越しの呼び出しはたどれない。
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


def calls_in(library: str) -> list[tuple[str, str, str, str]]:
    """(命令の番地, 呼ぶ側の番地, 呼ばれる側の番地, 呼ばれる側の名前)"""
    listing = subprocess.run(
        ["objdump", "-d", "-C", "--no-show-raw-insn", library], capture_output=True, text=True, check=True
    ).stdout
    caller, calls = "", []
    for line in listing.splitlines():
        if m := re.match(r"^([0-9a-f]+) <(.*)>:$", line):
            caller = m[1].lstrip("0")
        elif m := re.match(r"^\s*([0-9a-f]+):\s+(?:call|j[a-z]+)\s+([0-9a-f]+) <(.*?)>(?:\s|$)", line):
            if "+0x" not in m[3]:  # 関数の途中への分岐は、同じ関数の中
                calls.append((m[1], caller, m[2], re.sub(r"::<.*>$", "", m[3])))
    return calls


def own_lines(library: str, addresses: list[str]) -> dict[str, str]:
    """番地ごとの、最も内側の自分の行。"""
    if not addresses:
        return {}
    frames = subprocess.run(
        ["addr2line", "-a", "-i", "-e", library], input="\n".join(addresses), capture_output=True, text=True, check=True
    ).stdout
    found = {}
    for address, block in zip(addresses, re.split(r"^0x[0-9a-f]+\n", frames, flags=re.M)[1:]):
        if m := re.search(r"(crates/[^:\n]+\.rs):(\d+)", block):
            found[address] = f"{m[1]}:{m[2]}"
    return found


def sites(library: str) -> dict[str, set[str]]:
    calls = [call for call in calls_in(library) if not COMPILER_GUARD.search(call[3])]
    lines = own_lines(library, [address for address, *_ in calls])
    # 届くと落ちる関数の番地 → 落ち方。自分の行からの呼び出しで止め、std の中だけをさかのぼる。
    fatal = {target: name.split("::")[-1] for _, _, target, name in calls if FATAL.search(name)}
    growing = True
    while growing:
        growing = False
        for address, caller, target, _ in calls:
            if target in fatal and address not in lines and caller not in fatal:
                fatal[caller] = fatal[target]
                growing = True
    found: dict[str, set[str]] = {}
    for address, _, target, name in calls:
        if target in fatal and address in lines:
            how = fatal[target] if FATAL.search(name) else f"{name.split('::')[-1]} → {fatal[target]}"
            found.setdefault(lines[address], set()).add(how)
    return found


def source_line(path: str, number: int) -> str:
    """行の中身。`}` だけの行（変数の後始末）は、どの関数のものかを添える。"""
    lines = (ROOT / path).read_text().splitlines()
    text = lines[number - 1].strip()
    if text == "}":
        names = [m[1] for line in lines[:number] if (m := re.search(r"\bfn (\w+)", line))]
        text = f"}} of {names[-1]}" if names else text
    return text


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
            source = source_line(path, int(number))
            known = (path, source) in reviewed
            unknown += not known
            if not (check and known):
                print(f"{where} [{', '.join(sorted(kinds))}]\n    {source}")
    if check:
        print(f"panic sites not reviewed: {unknown}")
    return 1 if check and unknown else 0


sys.exit(main())
