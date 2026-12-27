"""ros2-abi のソースから構造体定義を拾い、レイアウトをCの静的アサートとして出すプログラムを作る。

--installed <出力先>: インストール済みのヘッダにある構造体だけを調べる（上流のソースが要らない）。
"""
import os
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
ABI = ROOT / "crates/ros2-abi/src"
INSTALLED = sys.argv[1:2] == ["--installed"]
OUT = pathlib.Path(sys.argv[2]) if INSTALLED else ROOT / "target/layout"
STRUCT = re.compile(
    r"((?:^[ \t]*(?:///|//|#\[)[^\n]*\n)*)^pub (struct|union) (\w+)(?:<[^>]*>)? \{\n(.*?)^\}", re.M | re.S
)

modules = [] if INSTALLED else sys.argv[1:]
modules = modules or sorted(p.stem for p in ABI.glob("*.rs") if p.stem != "lib")
if INSTALLED:
    modules.remove("rcl_impl")
headers, include_dirs, body = [], [], []
for module in modules:
    source = (ABI / f"{module}.rs").read_text()
    for line in re.findall(r"^//! c-headers: (.*)$", source, re.M):
        # "./" で始まるのは、上流のソースにしか無い非公開のヘッダ
        headers += [h for h in line.split() if h not in headers and not (INSTALLED and h.startswith("./"))]
    if not INSTALLED:
        include_dirs += re.findall(r"^//! c-include: (.*)$", source, re.M)
    for attributes, _, name, fields in STRUCT.findall(source):
        if "repr(C" not in attributes or "c-name: none" in attributes:
            continue
        if INSTALLED and name.endswith("_impl_t"):
            continue
        # Cの名前がtypedefでないときは `/// c-name: struct foo_s` と書く。
        alias = re.search(r"c-name: (.+)", attributes)
        c_name = alias.group(1).strip() if alias else name
        # ジェネリックな型は要素型でレイアウトが変わらないので u8 で代表させる。
        generic = re.search(rf"pub struct {name}<", source)
        path = f"ros2_abi::{module}::{name}" + ("::<u8>" if generic else "")
        body.append(f'    println!("_Static_assert(sizeof({c_name}) == {{}}, \\"sizeof {c_name}\\");", size_of::<{path}>());')
        body.append(f'    println!("_Static_assert(_Alignof({c_name}) == {{}}, \\"align {c_name}\\");", align_of::<{path}>());')
        for field in re.findall(r"^    pub (r#\w+|\w+):", fields, re.M):
            c_field = field.removeprefix("r#")
            if c_field == "wait_mark":  # 上流に無いメンバー。全体の大きさが同じことだけを確かめる
                continue
            body.append(
                f'    println!("_Static_assert(offsetof({c_name}, {c_field}) == {{}}, \\"{c_name}.{c_field}\\");", '
                f"core::mem::offset_of!({path}, {field}));"
            )
            body.append(
                f'    println!("_Static_assert(sizeof((({c_name} *)0)->{c_field}) == {{}}, \\"width of {c_name}.{c_field}\\");", '
                f"width(|s: &{path}| unsafe {{ &s.{field} }}));"
            )

if not body:
    sys.exit("no structs found")

(OUT / "src").mkdir(parents=True, exist_ok=True)
(OUT / "Cargo.toml").write_text(
    '[package]\nname = "layout"\nversion = "0.0.0"\nedition = "2024"\n\n'
    f'[dependencies]\nros2-abi = {{ path = "{os.path.relpath(ROOT, OUT.resolve())}/crates/ros2-abi" }}\n\n[workspace]\n'
)
(OUT / "include-dirs").write_text("".join(f"-I/ws/{d} " for d in include_dirs))
includes = "\n".join(f'    println!("#include <{h}>");' for h in ["stddef.h", *headers])
(OUT / "src/main.rs").write_text("#![allow(unused_unsafe)]\n"
    "fn width<T, F>(_: fn(&T) -> &F) -> usize {\n    size_of::<F>()\n}\n\n"
    "fn main() {\n" + includes + "\n" + "\n".join(body) + "\n}\n")
