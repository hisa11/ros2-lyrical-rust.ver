import pathlib
import re
import subprocess
import sys

OFFICIAL = pathlib.Path("/opt/ros/lyrical/lib")
OVERLAY = pathlib.Path("/ws/target/overlay/lib")
ALLOWED_NEEDED = {"libgcc_s.so.1", "ld-linux-x86-64.so.2", "libc.so.6"}


def run(*command):
    return subprocess.run(command, check=True, capture_output=True, text=True).stdout


def symbols(path):
    """公開シンボル -> (種別, サイズ)。関数のサイズは実装依存なので見ない。"""
    found = {}
    for line in run("nm", "-D", "--defined-only", "-S", str(path)).splitlines():
        fields = line.split()
        name, kind = fields[-1], fields[-2]
        size = int(fields[1], 16) if len(fields) == 4 else 0
        kind = "function" if kind in "TWi" else "data"
        found[name] = (kind, size if kind == "data" else 0)
    return found


def dynamic(path, tag):
    return set(re.findall(rf"\({tag}\).*\[(.*)\]", run("readelf", "-d", str(path))))


def allowed_missing():
    allowed = {}
    for line in pathlib.Path("/ws/tools/abi_allow_missing.txt").read_text().splitlines():
        line = line.split("#")[0].split()
        if line:
            allowed.setdefault(line[0], set()).add(line[1])
    return allowed


def main():
    names = sys.argv[1:] or sorted(p.name for p in OVERLAY.glob("*.so"))
    allowed = allowed_missing()
    failed = False
    for name in names:
        official, ours = OFFICIAL / name, OVERLAY / name
        want, have = symbols(official), symbols(ours)
        skip = allowed.get(name, set())
        problems = [f"missing  {s}" for s in sorted(want.keys() - have.keys() - skip)]
        problems += [f"extra    {s}" for s in sorted(have.keys() - want.keys())]
        problems += [
            f"differs  {s}: {want[s]} -> {have[s]}"
            for s in sorted(want.keys() & have.keys())
            if want[s] != have[s]
        ]
        if dynamic(official, "SONAME") != dynamic(ours, "SONAME"):
            problems.append(f"SONAME   {dynamic(ours, 'SONAME')}")
        extra = dynamic(ours, "NEEDED") - dynamic(official, "NEEDED") - ALLOWED_NEEDED
        problems += [f"NEEDED   {library}" for library in sorted(extra)]
        failed |= bool(problems)
        print(f"{name}: {len(want)} symbols, {'NG' if problems else 'ok'}"
              + (f" ({len(skip)} intentionally absent)" if skip else ""))
        for problem in problems:
            print("  " + problem)
    sys.exit(failed)


main()
