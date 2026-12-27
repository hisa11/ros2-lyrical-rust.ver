//! 使う範囲だけの `yaml.h`
use core::ffi::{CStr, c_char, c_int, c_uchar, c_uint};

pub const YAML_STREAM_START_EVENT: c_uint = 1;
pub const YAML_STREAM_END_EVENT: c_uint = 2;
pub const YAML_DOCUMENT_START_EVENT: c_uint = 3;
pub const YAML_DOCUMENT_END_EVENT: c_uint = 4;
pub const YAML_ALIAS_EVENT: c_uint = 5;
pub const YAML_SCALAR_EVENT: c_uint = 6;
pub const YAML_SEQUENCE_START_EVENT: c_uint = 7;
pub const YAML_SEQUENCE_END_EVENT: c_uint = 8;
pub const YAML_MAPPING_START_EVENT: c_uint = 9;
pub const YAML_MAPPING_END_EVENT: c_uint = 10;

pub const YAML_SINGLE_QUOTED_SCALAR_STYLE: c_uint = 2;
pub const YAML_DOUBLE_QUOTED_SCALAR_STYLE: c_uint = 3;

pub const YAML_BOOL_TAG: &CStr = c"tag:yaml.org,2002:bool";
pub const YAML_STR_TAG: &CStr = c"tag:yaml.org,2002:str";
pub const YAML_INT_TAG: &CStr = c"tag:yaml.org,2002:int";
pub const YAML_FLOAT_TAG: &CStr = c"tag:yaml.org,2002:float";
pub const BINARY_TAG: &CStr = c"tag:yaml.org,2002:binary";

#[repr(C)]
#[derive(Clone, Copy)]
pub struct yaml_mark_t {
    pub index: usize,
    pub line: usize,
    pub column: usize,
}

/// 本来は共用体だが、一番大きい `scalar` しか読まない。
#[repr(C)]
#[derive(Clone, Copy)]
pub struct yaml_scalar_t {
    pub anchor: *mut c_uchar,
    pub tag: *mut c_uchar,
    pub value: *mut c_uchar,
    pub length: usize,
    pub plain_implicit: c_int,
    pub quoted_implicit: c_int,
    pub style: c_uint,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct yaml_event_t {
    pub r#type: c_uint,
    pub scalar: yaml_scalar_t,
    pub start_mark: yaml_mark_t,
    pub end_mark: yaml_mark_t,
}

impl yaml_event_t {
    pub fn line(&self) -> c_uint {
        (self.start_mark.line as c_uint).wrapping_add(1)
    }
}

/// 中身には触らない。大きさは libyaml 0.2.5 のヘッダから。
#[repr(C, align(8))]
pub struct yaml_parser_t([u8; 480]);

// `yaml.h` を実際にコンパイルして得た値。
const _: () = {
    assert!(size_of::<yaml_event_t>() == 104);
    assert!(core::mem::offset_of!(yaml_event_t, scalar) == 8);
    assert!(core::mem::offset_of!(yaml_scalar_t, length) == 24);
    assert!(core::mem::offset_of!(yaml_scalar_t, style) == 40);
    assert!(core::mem::offset_of!(yaml_event_t, start_mark) == 56);
};

unsafe extern "C-unwind" {
    pub fn yaml_parser_initialize(parser: *mut yaml_parser_t) -> c_int;
    pub fn yaml_parser_delete(parser: *mut yaml_parser_t);
    pub fn yaml_parser_set_input_string(
        parser: *mut yaml_parser_t,
        input: *const c_uchar,
        size: usize,
    );
    pub fn yaml_parser_set_input_file(parser: *mut yaml_parser_t, file: *mut libc::FILE);
    pub fn yaml_parser_parse(parser: *mut yaml_parser_t, event: *mut yaml_event_t) -> c_int;
    pub fn yaml_event_delete(event: *mut yaml_event_t);
}

pub fn text(scalar: &yaml_scalar_t) -> *const c_char {
    scalar.value.cast_const().cast()
}
