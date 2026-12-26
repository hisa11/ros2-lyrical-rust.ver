"""ros2-abi のソースから構造体定義を拾い、レイアウトをCの静的アサートとして出すプログラムを作る。"""
import pathlib
import re
import sys

ABI = pathlib.Path("crates/ros2-abi/src")
OUT = pathlib.Path("target/layout")
STRUCT = re.compile(
    r"((?:^[ \t]*(?:///|//|#\[)[^\n]*\n)*)^pub (struct|union) (\w+)(?:<[^>]*>)? \{\n(.*?)^\}", re.M | re.S
)

modules = sys.argv[1:] or sorted(p.stem for p in ABI.glob("*.rs") if p.stem != "lib")
headers, include_dirs, body = [], [], []
for module in modules:
    source = (ABI / f"{module}.rs").read_text()
    for line in re.findall(r"^//! c-headers: (.*)$", source, re.M):
        headers += [h for h in line.split() if h not in headers]
    include_dirs += re.findall(r"^//! c-include: (.*)$", source, re.M)
    for attributes, _, name, fields in STRUCT.findall(source):
        if "repr(C" not in attributes or "c-name: none" in attributes:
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
    '[dependencies]\nros2-abi = { path = "../../crates/ros2-abi" }\n\n[workspace]\n'
)
(OUT / "include-dirs").write_text("".join(f"-I/ws/{d} " for d in include_dirs))
includes = "\n".join(f'    println!("#include <{h}>");' for h in ["stddef.h", *headers])
(OUT / "src/main.rs").write_text("#![allow(unused_unsafe)]\n"
    "fn width<T, F>(_: fn(&T) -> &F) -> usize {\n    size_of::<F>()\n}\n\n"
    "fn main() {\n" + includes + "\n" + "\n".join(body) + "\n}\n")
