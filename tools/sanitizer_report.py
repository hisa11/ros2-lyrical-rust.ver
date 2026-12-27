#!/usr/bin/env python3
"""tools/sanitized_tests.sh が集めた報告を、このリポジトリのコードが関わるものとそれ以外に分けて数える。"""
import collections
import re
import sys
from pathlib import Path

kind, package = sys.argv[1:]
root = Path("target/sanitized") / kind


def reports(variant):
    """(実行ファイル名, 報告) を順に返す。Python（テストの起動役）自身の報告は除く。"""
    for path in sorted((root / f"{package}-{variant}").glob("report.*")):
        executable = path.name.split(".", 1)[1].rsplit(".", 1)[0]
        if not executable.startswith(("python", "ctest", "cmake", "timeout")):
            yield executable, path.read_text(errors="replace")


def frames(stack):
    """検査用ライブラリ自身を除いた、内側からの呼び出し元。"""
    return [line.strip() for line in stack.splitlines()
            if re.match(r"\s+#\d+ ", line) and not re.search(r"lib[at]san|libsanitizer|sanitizer_common", line)]


LIBRARIES = ("rcutils|rmw|rosidl_runtime_c|rcl|rcl_yaml_param_parser|rcl_action|rcl_lifecycle|rcl_logging_interface"
             "|rmw_implementation")
# ソースの場所が分かる行と、ライブラリの中の番地だけの行がある。
OWN = re.compile(rf"\bcrates/|/upstream/(?!.*/test/).*/src/|[/(]lib(?:{LIBRARIES})\.so\+")


def is_own(stack):
    """読み書き・確保した本人（memcpy や malloc は検査用ライブラリの中なので、その呼び出し元）が、9つの .so の中か。"""
    return bool(OWN.search((frames(stack) or [""])[0]))


failed = 0
for variant in ("c", "rust") if kind == "address" else ("rust",):
    log = root / f"{package}-{variant}" / "ctest.log"
    summary = re.search(r"\d+% tests passed.*", log.read_text())
    names = re.findall(r"^\s*\d+ - (\S+) \((.*)\)", log.read_text(), re.M)
    print(f"[{package} {variant}] {summary[0] if summary else 'テストが走っていない'}")
    for name, why in names:
        print(f"    落ちた: {name} ({why})")
    if kind == "address":
        errors, leaks = collections.Counter(), collections.defaultdict(lambda: [0, 0])
        for executable, text in reports(variant):
            for error in re.findall(r"ERROR: AddressSanitizer: (\S+).*", text):
                errors[f"{executable}: {error}"] += 1
            for count, body in re.findall(r"^(?:Direct|Indirect) leak of \d+ byte\(s\) in (\d+) object\(s\).*\n((?:\s+#.*\n)+)", text, re.M):
                leaks[executable][not is_own(body)] += int(count)
        for name, count in errors.items():
            print(f"    メモリの誤り {name} x{count}")
        own = ", ".join(f"{name} {count[0]}" for name, count in sorted(leaks.items()) if count[0])
        print(f"    解放し忘れ（個数）: コア層が確保した分 {own or 'なし'}、それ以外（RMW・テスト自身） {sum(c[1] for c in leaks.values())}")
        failed += variant == "rust" and sum(errors.values())
    else:
        own, other = collections.Counter(), collections.Counter()
        for executable, text in reports(variant):
            for report in re.findall(r"WARNING: ThreadSanitizer: .*?(?:SUMMARY: .*|\Z)", text, re.S):
                stacks = [block for block in re.split(r"\n\s*\n", report) if re.search(r"(?:[Ww]rite|[Rr]ead) of size|Mutex|#0", block)]
                accesses = [block for block in stacks if re.search(r"(?:[Ww]rite|[Rr]ead) of size", block)] or stacks
                key = re.sub(r"\(BuildId.*", "", " / ".join((frames(block) or ["?"])[0][:120] for block in accesses))
                (own if any(is_own(block) for block in accesses) else other)[f"{executable}: {key}"] += 1
        print(f"    データ競合: このリポジトリのコード {sum(own.values())}、それ以外（RMW・テスト自身） {sum(other.values())}")
        for name, count in own.most_common(10):
            print(f"      x{count} {name}")
        failed += sum(own.values())
sys.exit(1 if failed else 0)
