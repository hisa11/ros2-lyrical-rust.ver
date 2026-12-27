//! `type_description/*__functions.h` と、それらの型自身の型記述（`*__description.c`）
//!
//! upstream は `type_description_interfaces` から生成したコードを複製して持っている。
//! `type_description/*.msg` はその元になった定義で、[`source_text`] を通してそのまま公開される。
//! 末尾の改行の有無まで含めて変えてはならない。
use core::ffi::CStr;
use core::ptr::null_mut;
use ros2_abi::rosidl::{
    rosidl_message_sequence as Sequence, rosidl_message_type_support_t, rosidl_runtime_c__String,
    rosidl_runtime_c__type_description__Field as Field,
    rosidl_runtime_c__type_description__FieldType as FieldType,
    rosidl_runtime_c__type_description__IndividualTypeDescription as IndividualTypeDescription,
    rosidl_runtime_c__type_description__KeyValue as KeyValue,
    rosidl_runtime_c__type_description__TypeDescription as TypeDescription,
    rosidl_runtime_c__type_description__TypeSource as TypeSource, rosidl_type_hash_t,
};

message!("rosidl_runtime_c__type_description__KeyValue", KeyValue { key, value });
message!(
    "rosidl_runtime_c__type_description__FieldType",
    FieldType { type_id, capacity, string_capacity, nested_type_name }
);
message!("rosidl_runtime_c__type_description__Field", Field { name, r#type, default_value });
message!(
    "rosidl_runtime_c__type_description__IndividualTypeDescription",
    IndividualTypeDescription { type_name, fields }
);
message!(
    "rosidl_runtime_c__type_description__TypeDescription",
    TypeDescription { type_description, referenced_type_descriptions }
);
message!(
    "rosidl_runtime_c__type_description__TypeSource",
    TypeSource { type_name, encoding, raw_file_contents }
);

// `FieldType.msg` の定数のうち、ここで使うもの。
const NESTED_TYPE: u8 = 1;
const UINT8: u8 = 3;
const UINT64: u8 = 9;
const STRING: u8 = 17;
const BOUNDED_STRING: u8 = 21;
const NESTED_TYPE_UNBOUNDED_SEQUENCE: u8 = 145;

/// 書き換えられない静的データ。
#[repr(transparent)]
struct Static<T>(T);
// SAFETY: 中のポインタは全て、書き換えない静的データを指す。
unsafe impl<T> Sync for Static<T> {}

const NO_TEXT: rosidl_runtime_c__String = rosidl_runtime_c__String::EMPTY;

/// 静的な文字列は upstream と同じく `capacity` に終端を数えない。
const fn text(value: &'static CStr) -> rosidl_runtime_c__String {
    let size = value.count_bytes();
    rosidl_runtime_c__String { data: value.as_ptr().cast_mut(), size, capacity: size }
}

const fn sequence<T>(items: &'static [T]) -> Sequence<T> {
    let data = if items.is_empty() { null_mut() } else { items.as_ptr().cast_mut() };
    Sequence { data, size: items.len(), capacity: items.len() }
}

const fn field(name: &'static CStr, type_id: u8) -> Field {
    let r#type = FieldType { type_id, capacity: 0, string_capacity: 0, nested_type_name: NO_TEXT };
    Field { name: text(name), r#type, default_value: NO_TEXT }
}

const fn nested_field<T: Described>(name: &'static CStr, type_id: u8) -> Field {
    let mut field = field(name, type_id);
    field.r#type.nested_type_name = text(T::NAME);
    field
}

const fn bounded_string_field(name: &'static CStr, string_capacity: u64) -> Field {
    let mut field = field(name, BOUNDED_STRING);
    field.r#type.string_capacity = string_capacity;
    field
}

const fn with_default(mut field: Field, default_value: &'static CStr) -> Field {
    field.default_value = text(default_value);
    field
}

/// 型記述を持つ型。
trait Described {
    const NAME: &'static CStr;
    const SOURCE: &'static [u8];
    const FIELDS: &'static [Field];
}

const fn description<T: Described>() -> IndividualTypeDescription {
    IndividualTypeDescription { type_name: text(T::NAME), fields: sequence(T::FIELDS) }
}

const fn source<T: Described>() -> TypeSource {
    TypeSource {
        type_name: text(T::NAME),
        encoding: text(c"msg"),
        raw_file_contents: rosidl_runtime_c__String {
            data: T::SOURCE.as_ptr().cast_mut().cast(),
            size: T::SOURCE.len(),
            capacity: T::SOURCE.len(),
        },
    }
}

/// upstream の生成コードは、末尾の改行を落とした文字列に、改行も数えた大きさを付けている。
/// 利用者からは最後の1バイトがNULに見えるので、同じ内容にする。
const fn source_text<const N: usize>(file: &[u8; N]) -> [u8; N] {
    let mut text = *file;
    text[N - 1] = 0;
    text
}

const fn type_hash(hex: &str) -> rosidl_type_hash_t {
    let mut hash = rosidl_type_hash_t { version: 1, ..rosidl_type_hash_t::ZERO };
    assert!(hex.len() == 2 * hash.value.len());
    let mut i = 0;
    while i < hash.value.len() {
        hash.value[i] = match u8::from_str_radix(hex.split_at(2 * i).1.split_at(2).0, 16) {
            Ok(byte) => byte,
            Err(_) => panic!("not a hexadecimal hash"),
        };
        i += 1;
    }
    hash
}

macro_rules! described {
    ($type:ident, $name:literal, $hash:literal, [$($referenced:ty),*], [$($field:expr),* $(,)?]) => {
        impl Described for $type {
            const NAME: &'static CStr = $name;
            const SOURCE: &'static [u8] = &source_text(include_bytes!(
                concat!("type_description/", stringify!($type), ".msg")));
            const FIELDS: &'static [Field] = &[$($field),*];
        }
        const _: () = {
            type Handle = rosidl_message_type_support_t;

            #[unsafe(export_name =
                concat!("rosidl_runtime_c__type_description__", stringify!($type), "__get_type_hash"))]
            extern "C-unwind" fn get_type_hash(_: *const Handle) -> *const rosidl_type_hash_t {
                static HASH: rosidl_type_hash_t = type_hash($hash);
                &raw const HASH
            }

            #[unsafe(export_name =
                concat!("rosidl_runtime_c__type_description__", stringify!($type), "__get_type_description"))]
            extern "C-unwind" fn get_type_description(_: *const Handle) -> *const TypeDescription {
                static DESCRIPTION: Static<TypeDescription> = Static(TypeDescription {
                    type_description: description::<$type>(),
                    referenced_type_descriptions: sequence(
                        const { &[$(description::<$referenced>()),*] }),
                });
                &raw const DESCRIPTION.0
            }

            #[unsafe(export_name = concat!("rosidl_runtime_c__type_description__", stringify!($type),
                "__get_individual_type_description_source"))]
            extern "C-unwind" fn get_source(_: *const Handle) -> *const TypeSource {
                static SOURCE: Static<TypeSource> = Static(source::<$type>());
                &raw const SOURCE.0
            }

            /// 自分自身、続いて参照する型の順。
            #[unsafe(export_name = concat!("rosidl_runtime_c__type_description__", stringify!($type),
                "__get_type_description_sources"))]
            extern "C-unwind" fn get_sources(_: *const Handle) -> *const Sequence<TypeSource> {
                static SOURCES: Static<Sequence<TypeSource>> = Static(sequence(
                    const { &[source::<$type>() $(, source::<$referenced>())*] }));
                &raw const SOURCES.0
            }
        };
    };
}
described!(
    KeyValue,
    c"type_description_interfaces/msg/KeyValue",
    "274fe56bf14f33c7512e34c646a37579ee36779f745f049a9760763e817f0c42",
    [],
    [field(c"key", STRING), field(c"value", STRING)]
);
described!(
    FieldType,
    c"type_description_interfaces/msg/FieldType",
    "a70b6dd919645a03a3586f7f821defbc886ea3e531a1d95cc0f380a3973ccaa6",
    [],
    [
        with_default(field(c"type_id", UINT8), c"0"),
        field(c"capacity", UINT64),
        field(c"string_capacity", UINT64),
        bounded_string_field(c"nested_type_name", 255),
    ]
);
described!(
    Field,
    c"type_description_interfaces/msg/Field",
    "c0b01379cd4226281285ccaf6be46653968f855f7c5e41614ff5d7a854efef7c",
    [FieldType],
    [
        field(c"name", STRING),
        nested_field::<FieldType>(c"type", NESTED_TYPE),
        field(c"default_value", STRING),
    ]
);
described!(
    IndividualTypeDescription,
    c"type_description_interfaces/msg/IndividualTypeDescription",
    "55c827d86c3c141bdd318fe6c22e11190e4d3b37c8f4f9751a084aa05ce96560",
    [Field, FieldType],
    [
        bounded_string_field(c"type_name", 255),
        nested_field::<Field>(c"fields", NESTED_TYPE_UNBOUNDED_SEQUENCE),
    ]
);
described!(
    TypeDescription,
    c"type_description_interfaces/msg/TypeDescription",
    "739f2508c9fa3a6f330913ff5b9d25fb74159a077da71e1087f51a60c12a080b",
    [Field, FieldType, IndividualTypeDescription],
    [
        nested_field::<IndividualTypeDescription>(c"type_description", NESTED_TYPE),
        nested_field::<IndividualTypeDescription>(
            c"referenced_type_descriptions",
            NESTED_TYPE_UNBOUNDED_SEQUENCE
        ),
    ]
);
described!(
    TypeSource,
    c"type_description_interfaces/msg/TypeSource",
    "faeaec7596c04ecf5b6e99ad225e4c7cbb997ad5435f793526fb3984d011aae5",
    [],
    [field(c"type_name", STRING), field(c"encoding", STRING), field(c"raw_file_contents", STRING),]
);
