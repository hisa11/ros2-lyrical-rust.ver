//! スカラーの文字列を値に直す
use core::ffi::{CStr, c_char, c_int, c_uchar, c_uint, c_void};
use core::ptr::null_mut;
use ros2_abi::rcl_yaml_param_parser::rcl_byte_array_t;
use ros2_abi::rcutils::*;
use ros2_abi::{check_allocator, check_arg};
use std::sync::OnceLock;

use crate::libyaml::*;
use crate::*;

/// ポインタを持つものは、渡されたallocatorの領域を所有する。
pub enum Value {
    Bool(bool),
    Int(i64),
    Double(f64),
    String(*mut c_char),
    Bytes(rcl_byte_array_t),
}

impl Value {
    pub fn data_type(&self) -> data_types_t {
        match self {
            Value::Bool(_) => DATA_TYPE_BOOL,
            Value::Int(_) => DATA_TYPE_INT64,
            Value::Double(_) => DATA_TYPE_DOUBLE,
            Value::String(_) => DATA_TYPE_STRING,
            Value::Bytes(_) => DATA_TYPE_BYTE,
        }
    }

    /// 1個の値を置く領域を確保して移す。失敗時はnull。
    pub unsafe fn into_boxed(self, allocator: &rcutils_allocator_t) -> *mut c_void {
        unsafe fn boxed<T>(value: T, allocator: &rcutils_allocator_t) -> *mut c_void {
            let out = allocator.zalloc(1, size_of::<T>()).cast::<T>();
            if !out.is_null() {
                out.write(value);
            }
            out.cast()
        }
        match self {
            Value::Bool(value) => boxed(value, allocator),
            Value::Int(value) => boxed(value, allocator),
            Value::Double(value) => boxed(value, allocator),
            Value::String(value) => value.cast(),
            Value::Bytes(value) => {
                let values = value.values;
                let out = boxed(value, allocator);
                if out.is_null() {
                    allocator.free(values.cast());
                }
                out
            }
        }
    }
}

fn parse_bool(value: &[u8]) -> Option<bool> {
    match value {
        b"Y" | b"y" | b"yes" | b"Yes" | b"YES" | b"true" | b"True" | b"TRUE" | b"on" | b"On"
        | b"ON" => Some(true),
        b"N" | b"n" | b"no" | b"No" | b"NO" | b"false" | b"False" | b"FALSE" | b"off" | b"Off"
        | b"OFF" => Some(false),
        _ => None,
    }
}

unsafe fn errno() -> &'static mut c_int {
    &mut *libc::__errno_location()
}

unsafe extern "C-unwind" {
    /// C23の `strtoll`。上流のビルドが使うのはこちらで、`0b101` も読む。
    #[link_name = "__isoc23_strtoll"]
    fn strtoll(value: *const c_char, end: *mut *mut c_char, base: c_int) -> i64;
}

/// 受け付ける綴り（16進、8進、2進、前の空白など）を上流と揃えるため、libc の変換をそのまま使う。
unsafe fn parse_int(value: &CStr) -> Option<i64> {
    let mut end = null_mut();
    *errno() = 0;
    let parsed = strtoll(value.as_ptr(), &mut end, 0);
    (*errno() == 0 && end.cast_const() != value.as_ptr() && *end == 0).then_some(parsed)
}

/// プロセスのロケールで小数点が `,` になっていても `.` で読むためのロケール。
fn c_locale() -> libc::locale_t {
    static LOCALE: OnceLock<usize> = OnceLock::new();
    // SAFETY: 引数は定数。解放しないので、どのスレッドからいつ使ってもよい。
    *LOCALE.get_or_init(|| unsafe {
        libc::newlocale(libc::LC_NUMERIC_MASK, c"C".as_ptr(), null_mut()) as usize
    }) as libc::locale_t
}

unsafe extern "C-unwind" {
    fn strtod_l(value: *const c_char, end: *mut *mut c_char, locale: libc::locale_t) -> f64;
}

unsafe fn parse_double(value: &CStr) -> Option<f64> {
    match value.to_bytes() {
        b".nan" | b".NaN" | b".NAN" => return Some(f64::NAN),
        b".inf" | b".Inf" | b".INF" | b"+.inf" | b"+.Inf" | b"+.INF" => return Some(f64::INFINITY),
        b"-.inf" | b"-.Inf" | b"-.INF" => return Some(f64::NEG_INFINITY),
        _ => {}
    }
    let locale = c_locale();
    if locale.is_null() {
        return None;
    }
    let mut end = null_mut();
    *errno() = 0;
    let parsed = strtod_l(value.as_ptr(), &mut end, locale);
    (*errno() == 0 && end.cast_const() != value.as_ptr() && *end == 0).then_some(parsed)
}

unsafe fn parse_binary(value: &CStr, allocator: &rcutils_allocator_t) -> Option<Value> {
    let mut decoded = rcutils_uint8_array_t::ZERO;
    (rcutils_decode_base64(value.as_ptr(), &mut decoded, allocator) == RCUTILS_RET_OK).then_some(
        Value::Bytes(rcl_byte_array_t { values: decoded.buffer, size: decoded.buffer_length }),
    )
}

pub unsafe fn is_supported_tag(tag: *const c_char) -> bool {
    [YAML_BOOL_TAG, YAML_STR_TAG, YAML_INT_TAG, YAML_FLOAT_TAG, BINARY_TAG]
        .contains(&CStr::from_ptr(tag))
}

pub unsafe fn interpret(
    value: *const c_char,
    style: c_uint,
    tag: *const c_char,
    allocator: &rcutils_allocator_t,
) -> Option<Value> {
    let text = CStr::from_ptr(value);
    let string = || {
        let copy = allocator.dup_bytes(value, text.count_bytes());
        (!copy.is_null()).then_some(Value::String(copy))
    };
    if !tag.is_null() {
        let tag = CStr::from_ptr(tag);
        return if tag == YAML_STR_TAG {
            string()
        } else if tag == YAML_BOOL_TAG {
            parse_bool(text.to_bytes()).map(Value::Bool)
        } else if tag == YAML_INT_TAG {
            parse_int(text).map(Value::Int)
        } else if tag == YAML_FLOAT_TAG {
            parse_double(text).map(Value::Double)
        } else if tag == BINARY_TAG {
            parse_binary(text, allocator)
        } else {
            None
        };
    }
    if style != YAML_SINGLE_QUOTED_SCALAR_STYLE && style != YAML_DOUBLE_QUOTED_SCALAR_STYLE {
        if let Some(value) = parse_bool(text.to_bytes()) {
            return Some(Value::Bool(value));
        }
        if let Some(value) = parse_int(text) {
            return Some(Value::Int(value));
        }
        if let Some(value) = parse_double(text) {
            return Some(Value::Double(value));
        }
    }
    string()
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn get_value(
    value: *const c_char,
    style: c_uint,
    tag: *const c_uchar,
    val_type: *mut data_types_t,
    allocator: rcutils_allocator_t,
) -> *mut c_void {
    check_arg!(value, null_mut());
    check_arg!(val_type, null_mut());
    check_allocator!(&allocator, c"allocator is invalid", null_mut());
    match interpret(value, style, tag.cast(), &allocator) {
        Some(value) => {
            *val_type = value.data_type();
            value.into_boxed(&allocator)
        }
        None => null_mut(),
    }
}
