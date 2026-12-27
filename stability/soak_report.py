"""soak の結果をまとめる。暖機（全体の1/3）を除いた傾きを、C版とRust版で並べる。"""
import pathlib
import re
import sys

out = pathlib.Path(sys.argv[1])


def rows(path):
    found = []
    for line in path.read_text(errors="replace").splitlines():
        if re.match(r"(robot|peer) t=", line):
            found.append({k: v for k, v in re.findall(r"(\w+)=([\d./]+)", line)})
    return found


def slope(samples, key):
    """最小二乗の傾き（1時間あたり）と、最初から最後までの差"""
    xs = [float(s["t"]) / 3600 for s in samples]
    ys = [float(s[key]) for s in samples]
    mx, my = sum(xs) / len(xs), sum(ys) / len(ys)
    spread = sum((x - mx) ** 2 for x in xs)
    return sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / spread if spread else 0.0


print(f"{'':34}{'時間':>6}{'RSS MB':>8}{'傾き KB/h':>11}{'heap 傾き':>11}{'fd':>9}{'thread':>9}  抜け/未応答/最悪遅延")
for path in sorted(out.glob("*-robot.txt"), key=lambda p: (p.stem.split("-")[1], p.stem)):
    for role in ("robot", "peer"):
        samples = rows(path.with_name(path.name.replace("robot", role)))
        warm = [s for s in samples if float(s["t"]) >= float(samples[-1]["t"]) / 3] if samples else []
        if len(warm) < 3:
            continue
        first, last = warm[0], warm[-1]
        text = (f"{path.stem.removesuffix('-robot') + ' ' + role:34}{float(last['t']) / 3600:6.2f}"
                f"{float(last['rss']) / 1024:8.1f}{slope(warm, 'rss'):11.0f}{slope(warm, 'heap'):11.0f}"
                f"{first['fd'] + '→' + last['fd']:>9}{first['threads'] + '→' + last['threads']:>9}")
        if role == "robot":
            late = sorted(float(s["late_us"]) for s in warm)
            trip = sorted(float(s["rtt_us"]) for s in warm)
            text += (f"  送信 {last['sent']} 抜け {last['lost']} service {last['service']} action {last['action']}"
                     f" 生成破棄 {last['churn']} 周期遅れ中央/最大 {late[len(late) // 2]:.0f}/{late[-1]:.0f}us"
                     f" 往復 {trip[len(trip) // 2]:.0f}/{trip[-1]:.0f}us")
        print(text)
for path in sorted(out.glob("*-exit")):
    print(path.stem, path.read_text().split("\n")[:2])
