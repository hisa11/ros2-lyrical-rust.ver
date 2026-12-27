//! `rosidl_runtime_c`
//!
//! c-headers: rosidl_runtime_c/message_type_support_struct.h rosidl_runtime_c/service_type_support_struct.h
//! c-headers: rosidl_runtime_c/action_type_support_struct.h rosidl_runtime_c/primitives_sequence.h
//! c-headers: rosidl_runtime_c/string.h rosidl_runtime_c/u16string.h rosidl_runtime_c/type_hash.h
//! c-headers: rosidl_runtime_c/sequence_bound.h rosidl_runtime_c/type_description/type_description__struct.h
//! c-headers: rosidl_runtime_c/type_description/type_source__struct.h
//! c-headers: rosidl_runtime_c/type_description/key_value__struct.h
use core::ffi::{c_char, c_void};
use core::ptr::null_mut;

use crate::rcutils::{rcutils_allocator_t, rcutils_ret_t};

pub const ROSIDL_TYPE_HASH_VERSION_UNSET: u8 = 0;
pub const ROSIDL_TYPE_HASH_SIZE: usize = 32;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct rosidl_type_hash_t {
    pub version: u8,
    pub value: [u8; ROSIDL_TYPE_HASH_SIZE],
}

impl rosidl_type_hash_t {
    pub const ZERO: Self =
        Self { version: ROSIDL_TYPE_HASH_VERSION_UNSET, value: [0; ROSIDL_TYPE_HASH_SIZE] };
}

/// `ROSIDL_RUNTIME_C__PRIMITIVE_SEQUENCE` が作る構造体は要素型が違うだけなので共通にする。
/// 文字列のシーケンスもこの形で、2つのフラグは使われないまま付いている。
///
/// c-name: rosidl_runtime_c__uint8__Sequence
#[repr(C)]
pub struct rosidl_sequence<T> {
    pub data: *mut T,
    pub size: usize,
    pub capacity: usize,
    pub is_rosidl_buffer: bool,
    pub owns_rosidl_buffer: bool,
}

/// 文字列は文字の型が違うだけなので共通にする。`data` はNUL終端され、`capacity` は終端を含む。
///
/// c-name: rosidl_runtime_c__String
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rosidl_string<C> {
    pub data: *mut C,
    pub size: usize,
    pub capacity: usize,
}
pub type rosidl_runtime_c__String = rosidl_string<c_char>;
pub type rosidl_runtime_c__U16String = rosidl_string<u16>;

impl<C> rosidl_string<C> {
    pub const EMPTY: Self = Self { data: null_mut(), size: 0, capacity: 0 };
}

pub type rosidl_runtime_c__String__Sequence = rosidl_sequence<rosidl_runtime_c__String>;
pub type rosidl_runtime_c__U16String__Sequence = rosidl_sequence<rosidl_runtime_c__U16String>;

/// メッセージのシーケンス。[`rosidl_sequence`] の先頭3つのメンバーだけを持つ。
///
/// c-name: rosidl_runtime_c__type_description__Field__Sequence
#[repr(C)]
#[derive(Clone, Copy)]
pub struct rosidl_message_sequence<T> {
    pub data: *mut T,
    pub size: usize,
    pub capacity: usize,
}

impl<T> rosidl_message_sequence<T> {
    pub const EMPTY: Self = Self { data: null_mut(), size: 0, capacity: 0 };
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rosidl_runtime_c__type_description__KeyValue {
    pub key: rosidl_runtime_c__String,
    pub value: rosidl_runtime_c__String,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rosidl_runtime_c__type_description__FieldType {
    pub type_id: u8,
    pub capacity: u64,
    pub string_capacity: u64,
    pub nested_type_name: rosidl_runtime_c__String,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rosidl_runtime_c__type_description__Field {
    pub name: rosidl_runtime_c__String,
    pub r#type: rosidl_runtime_c__type_description__FieldType,
    pub default_value: rosidl_runtime_c__String,
}

pub type rosidl_runtime_c__type_description__Field__Sequence =
    rosidl_message_sequence<rosidl_runtime_c__type_description__Field>;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rosidl_runtime_c__type_description__IndividualTypeDescription {
    pub type_name: rosidl_runtime_c__String,
    pub fields: rosidl_runtime_c__type_description__Field__Sequence,
}

pub type rosidl_runtime_c__type_description__IndividualTypeDescription__Sequence =
    rosidl_message_sequence<rosidl_runtime_c__type_description__IndividualTypeDescription>;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rosidl_runtime_c__type_description__TypeDescription {
    pub type_description: rosidl_runtime_c__type_description__IndividualTypeDescription,
    pub referenced_type_descriptions:
        rosidl_runtime_c__type_description__IndividualTypeDescription__Sequence,
}

pub type rosidl_runtime_c__type_description__TypeDescription__Sequence =
    rosidl_message_sequence<rosidl_runtime_c__type_description__TypeDescription>;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rosidl_runtime_c__type_description__TypeSource {
    pub type_name: rosidl_runtime_c__String,
    pub encoding: rosidl_runtime_c__String,
    pub raw_file_contents: rosidl_runtime_c__String,
}

pub type rosidl_runtime_c__type_description__TypeSource__Sequence =
    rosidl_message_sequence<rosidl_runtime_c__type_description__TypeSource>;

type Getter<Handle, T> = Option<unsafe extern "C-unwind" fn(*const Handle) -> *const T>;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rosidl_message_type_support_t {
    pub typesupport_identifier: *const c_char,
    pub data: *const c_void,
    pub func: rosidl_message_typesupport_handle_function,
    pub get_type_hash_func: Getter<Self, rosidl_type_hash_t>,
    pub get_type_description_func:
        Getter<Self, rosidl_runtime_c__type_description__TypeDescription>,
    pub get_type_description_sources_func:
        Getter<Self, rosidl_runtime_c__type_description__TypeSource__Sequence>,
}

pub type rosidl_message_typesupport_handle_function = Option<
    unsafe extern "C-unwind" fn(
        *const rosidl_message_type_support_t,
        *const c_char,
    ) -> *const rosidl_message_type_support_t,
>;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rosidl_service_introspection_info_t {
    pub event_type: u8,
    pub stamp_sec: i32,
    pub stamp_nanosec: u32,
    pub client_gid: [u8; 16],
    pub sequence_number: i64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rosidl_service_type_support_t {
    pub typesupport_identifier: *const c_char,
    pub data: *const c_void,
    pub func: rosidl_service_typesupport_handle_function,
    pub request_typesupport: *const rosidl_message_type_support_t,
    pub response_typesupport: *const rosidl_message_type_support_t,
    pub event_typesupport: *const rosidl_message_type_support_t,
    pub event_message_create_handle_function: rosidl_event_message_create_handle_function_function,
    pub event_message_destroy_handle_function:
        rosidl_event_message_destroy_handle_function_function,
    pub get_type_hash_func: Getter<Self, rosidl_type_hash_t>,
    pub get_type_description_func:
        Getter<Self, rosidl_runtime_c__type_description__TypeDescription>,
    pub get_type_description_sources_func:
        Getter<Self, rosidl_runtime_c__type_description__TypeSource__Sequence>,
}

pub type rosidl_service_typesupport_handle_function = Option<
    unsafe extern "C-unwind" fn(
        *const rosidl_service_type_support_t,
        *const c_char,
    ) -> *const rosidl_service_type_support_t,
>;
pub type rosidl_event_message_create_handle_function_function = Option<
    unsafe extern "C-unwind" fn(
        info: *const rosidl_service_introspection_info_t,
        allocator: *mut rcutils_allocator_t,
        request_message: *const c_void,
        response_message: *const c_void,
    ) -> *mut c_void,
>;
pub type rosidl_event_message_destroy_handle_function_function = Option<
    unsafe extern "C-unwind" fn(
        event_message: *mut c_void,
        allocator: *mut rcutils_allocator_t,
    ) -> bool,
>;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rosidl_action_type_support_t {
    pub goal_service_type_support: *const rosidl_service_type_support_t,
    pub result_service_type_support: *const rosidl_service_type_support_t,
    pub cancel_service_type_support: *const rosidl_service_type_support_t,
    pub feedback_message_type_support: *const rosidl_message_type_support_t,
    pub status_message_type_support: *const rosidl_message_type_support_t,
    pub get_type_hash_func: Getter<Self, rosidl_type_hash_t>,
    pub get_type_description_func:
        Getter<Self, rosidl_runtime_c__type_description__TypeDescription>,
    pub get_type_description_sources_func:
        Getter<Self, rosidl_runtime_c__type_description__TypeSource__Sequence>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct rosidl_runtime_c__Sequence__bound {
    pub typesupport_identifier: *const c_char,
    pub data: *const c_void,
    pub func: Option<unsafe extern "C-unwind" fn(*const Self, *const c_char) -> *const Self>,
}

unsafe extern "C-unwind" {
    pub fn rosidl_get_zero_initialized_type_hash() -> rosidl_type_hash_t;
    pub fn rosidl_stringify_type_hash(
        type_hash: *const rosidl_type_hash_t,
        allocator: rcutils_allocator_t,
        output_string: *mut *mut c_char,
    ) -> rcutils_ret_t;
    pub fn rosidl_parse_type_hash_string(
        type_hash_string: *const c_char,
        hash_out: *mut rosidl_type_hash_t,
    ) -> rcutils_ret_t;

    pub fn rosidl_get_zero_initialized_message_type_support_handle() -> rosidl_message_type_support_t;
    pub fn get_message_typesupport_handle(
        handle: *const rosidl_message_type_support_t,
        identifier: *const c_char,
    ) -> *const rosidl_message_type_support_t;
    pub fn get_service_typesupport_handle(
        handle: *const rosidl_service_type_support_t,
        identifier: *const c_char,
    ) -> *const rosidl_service_type_support_t;

    pub fn rosidl_runtime_c__String__assign(
        str: *mut rosidl_runtime_c__String,
        value: *const c_char,
    ) -> bool;
    pub fn rosidl_runtime_c__String__assignn(
        str: *mut rosidl_runtime_c__String,
        value: *const c_char,
        n: usize,
    ) -> bool;
    pub fn rosidl_runtime_c__String__resize(str: *mut rosidl_runtime_c__String, n: usize) -> bool;
    pub fn rosidl_runtime_c__U16String__assign(
        str: *mut rosidl_runtime_c__U16String,
        value: *const u16,
    ) -> bool;
    pub fn rosidl_runtime_c__U16String__assignn(
        str: *mut rosidl_runtime_c__U16String,
        value: *const u16,
        n: usize,
    ) -> bool;
    pub fn rosidl_runtime_c__U16String__assignn_from_char(
        str: *mut rosidl_runtime_c__U16String,
        value: *const c_char,
        n: usize,
    ) -> bool;
    pub fn rosidl_runtime_c__U16String__resize(
        str: *mut rosidl_runtime_c__U16String,
        n: usize,
    ) -> bool;
    pub fn rosidl_runtime_c__U16String__len(value: *const u16) -> usize;
}

/// 上流のコード生成が型ごとに作る、同じ形の関数群の宣言。
macro_rules! element_functions {
    ($type:ty, $sequence:ty {
        $init:ident, $fini:ident, $are_equal:ident, $copy:ident $(, $create:ident, $destroy:ident)?;
        $sequence_init:ident, $sequence_fini:ident, $sequence_are_equal:ident,
        $sequence_copy:ident, $sequence_create:ident, $sequence_destroy:ident $(,)?
    }) => {
        unsafe extern "C-unwind" {
            pub fn $init(this: *mut $type) -> bool;
            pub fn $fini(this: *mut $type);
            pub fn $are_equal(lhs: *const $type, rhs: *const $type) -> bool;
            pub fn $copy(input: *const $type, output: *mut $type) -> bool;
            $(
                pub fn $create() -> *mut $type;
                pub fn $destroy(this: *mut $type);
            )?
            pub fn $sequence_init(
                sequence: *mut $sequence,
                size: usize,
            ) -> bool;
            pub fn $sequence_fini(sequence: *mut $sequence);
            pub fn $sequence_are_equal(
                lhs: *const $sequence,
                rhs: *const $sequence,
            ) -> bool;
            pub fn $sequence_copy(
                input: *const $sequence,
                output: *mut $sequence,
            ) -> bool;
            pub fn $sequence_create(size: usize) -> *mut $sequence;
            pub fn $sequence_destroy(sequence: *mut $sequence);
        }
    };
}
element_functions! { rosidl_runtime_c__String, rosidl_runtime_c__String__Sequence {
    rosidl_runtime_c__String__init,
    rosidl_runtime_c__String__fini,
    rosidl_runtime_c__String__are_equal,
    rosidl_runtime_c__String__copy;
    rosidl_runtime_c__String__Sequence__init,
    rosidl_runtime_c__String__Sequence__fini,
    rosidl_runtime_c__String__Sequence__are_equal,
    rosidl_runtime_c__String__Sequence__copy,
    rosidl_runtime_c__String__Sequence__create,
    rosidl_runtime_c__String__Sequence__destroy,
} }
element_functions! { rosidl_runtime_c__U16String, rosidl_runtime_c__U16String__Sequence {
    rosidl_runtime_c__U16String__init,
    rosidl_runtime_c__U16String__fini,
    rosidl_runtime_c__U16String__are_equal,
    rosidl_runtime_c__U16String__copy;
    rosidl_runtime_c__U16String__Sequence__init,
    rosidl_runtime_c__U16String__Sequence__fini,
    rosidl_runtime_c__U16String__Sequence__are_equal,
    rosidl_runtime_c__U16String__Sequence__copy,
    rosidl_runtime_c__U16String__Sequence__create,
    rosidl_runtime_c__U16String__Sequence__destroy,
} }
element_functions! { rosidl_runtime_c__type_description__Field, rosidl_runtime_c__type_description__Field__Sequence {
    rosidl_runtime_c__type_description__Field__init,
    rosidl_runtime_c__type_description__Field__fini,
    rosidl_runtime_c__type_description__Field__are_equal,
    rosidl_runtime_c__type_description__Field__copy,
    rosidl_runtime_c__type_description__Field__create,
    rosidl_runtime_c__type_description__Field__destroy;
    rosidl_runtime_c__type_description__Field__Sequence__init,
    rosidl_runtime_c__type_description__Field__Sequence__fini,
    rosidl_runtime_c__type_description__Field__Sequence__are_equal,
    rosidl_runtime_c__type_description__Field__Sequence__copy,
    rosidl_runtime_c__type_description__Field__Sequence__create,
    rosidl_runtime_c__type_description__Field__Sequence__destroy,
} }
element_functions! { rosidl_runtime_c__type_description__IndividualTypeDescription, rosidl_runtime_c__type_description__IndividualTypeDescription__Sequence {
    rosidl_runtime_c__type_description__IndividualTypeDescription__init,
    rosidl_runtime_c__type_description__IndividualTypeDescription__fini,
    rosidl_runtime_c__type_description__IndividualTypeDescription__are_equal,
    rosidl_runtime_c__type_description__IndividualTypeDescription__copy,
    rosidl_runtime_c__type_description__IndividualTypeDescription__create,
    rosidl_runtime_c__type_description__IndividualTypeDescription__destroy;
    rosidl_runtime_c__type_description__IndividualTypeDescription__Sequence__init,
    rosidl_runtime_c__type_description__IndividualTypeDescription__Sequence__fini,
    rosidl_runtime_c__type_description__IndividualTypeDescription__Sequence__are_equal,
    rosidl_runtime_c__type_description__IndividualTypeDescription__Sequence__copy,
    rosidl_runtime_c__type_description__IndividualTypeDescription__Sequence__create,
    rosidl_runtime_c__type_description__IndividualTypeDescription__Sequence__destroy,
} }
element_functions! { rosidl_runtime_c__type_description__TypeDescription, rosidl_runtime_c__type_description__TypeDescription__Sequence {
    rosidl_runtime_c__type_description__TypeDescription__init,
    rosidl_runtime_c__type_description__TypeDescription__fini,
    rosidl_runtime_c__type_description__TypeDescription__are_equal,
    rosidl_runtime_c__type_description__TypeDescription__copy,
    rosidl_runtime_c__type_description__TypeDescription__create,
    rosidl_runtime_c__type_description__TypeDescription__destroy;
    rosidl_runtime_c__type_description__TypeDescription__Sequence__init,
    rosidl_runtime_c__type_description__TypeDescription__Sequence__fini,
    rosidl_runtime_c__type_description__TypeDescription__Sequence__are_equal,
    rosidl_runtime_c__type_description__TypeDescription__Sequence__copy,
    rosidl_runtime_c__type_description__TypeDescription__Sequence__create,
    rosidl_runtime_c__type_description__TypeDescription__Sequence__destroy,
} }
element_functions! { rosidl_runtime_c__type_description__TypeSource, rosidl_runtime_c__type_description__TypeSource__Sequence {
    rosidl_runtime_c__type_description__TypeSource__init,
    rosidl_runtime_c__type_description__TypeSource__fini,
    rosidl_runtime_c__type_description__TypeSource__are_equal,
    rosidl_runtime_c__type_description__TypeSource__copy,
    rosidl_runtime_c__type_description__TypeSource__create,
    rosidl_runtime_c__type_description__TypeSource__destroy;
    rosidl_runtime_c__type_description__TypeSource__Sequence__init,
    rosidl_runtime_c__type_description__TypeSource__Sequence__fini,
    rosidl_runtime_c__type_description__TypeSource__Sequence__are_equal,
    rosidl_runtime_c__type_description__TypeSource__Sequence__copy,
    rosidl_runtime_c__type_description__TypeSource__Sequence__create,
    rosidl_runtime_c__type_description__TypeSource__Sequence__destroy,
} }
