//! `rcl/type_hash.h`
//!
//! ハッシュは通信相手と突き合わせる値なので、元になるJSONは1バイトも変えられない。
//! 上流と同じく libyaml の emitter に同じ指定で書かせる。
use core::ffi::{CStr, c_char, c_int, c_uchar, c_uint, c_void};
use core::mem::MaybeUninit;
use core::ptr::null;
use ros2_abi::interfaces::*;
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rosidl::*;
use ros2_abi::{check_arg, set_error};

/// `problem` より後ろには触らない。大きさは libyaml 0.2.5 のヘッダをコンパイルして得た値。
#[repr(C, align(8))]
struct yaml_emitter_t {
    error: c_uint,
    problem: *const c_char,
    rest: [u8; 416],
}

#[repr(C, align(8))]
struct yaml_event_t([u8; 104]);

const _: () = {
    assert!(size_of::<yaml_emitter_t>() == 432);
    assert!(core::mem::offset_of!(yaml_emitter_t, problem) == 8);
};

const YAML_UTF8_ENCODING: c_uint = 1;
const YAML_PLAIN_SCALAR_STYLE: c_uint = 1;
const YAML_DOUBLE_QUOTED_SCALAR_STYLE: c_uint = 3;
const YAML_FLOW_SEQUENCE_STYLE: c_uint = 2;
const YAML_FLOW_MAPPING_STYLE: c_uint = 2;

type WriteHandler =
    unsafe extern "C-unwind" fn(data: *mut c_void, buffer: *mut c_uchar, size: usize) -> c_int;

unsafe extern "C-unwind" {
    fn yaml_emitter_initialize(emitter: *mut yaml_emitter_t) -> c_int;
    fn yaml_emitter_delete(emitter: *mut yaml_emitter_t);
    fn yaml_emitter_set_width(emitter: *mut yaml_emitter_t, width: c_int);
    fn yaml_emitter_set_break(emitter: *mut yaml_emitter_t, line_break: c_int);
    fn yaml_emitter_set_output(
        emitter: *mut yaml_emitter_t,
        handler: WriteHandler,
        data: *mut c_void,
    );
    fn yaml_emitter_emit(emitter: *mut yaml_emitter_t, event: *mut yaml_event_t) -> c_int;
    fn yaml_stream_start_event_initialize(event: *mut yaml_event_t, encoding: c_uint) -> c_int;
    fn yaml_stream_end_event_initialize(event: *mut yaml_event_t) -> c_int;
    fn yaml_document_start_event_initialize(
        event: *mut yaml_event_t,
        version_directive: *mut c_void,
        tag_directives_start: *mut c_void,
        tag_directives_end: *mut c_void,
        implicit: c_int,
    ) -> c_int;
    fn yaml_document_end_event_initialize(event: *mut yaml_event_t, implicit: c_int) -> c_int;
    fn yaml_scalar_event_initialize(
        event: *mut yaml_event_t,
        anchor: *const c_uchar,
        tag: *const c_uchar,
        value: *const c_uchar,
        length: c_int,
        plain_implicit: c_int,
        quoted_implicit: c_int,
        style: c_uint,
    ) -> c_int;
    fn yaml_sequence_start_event_initialize(
        event: *mut yaml_event_t,
        anchor: *const c_uchar,
        tag: *const c_uchar,
        implicit: c_int,
        style: c_uint,
    ) -> c_int;
    fn yaml_sequence_end_event_initialize(event: *mut yaml_event_t) -> c_int;
    fn yaml_mapping_start_event_initialize(
        event: *mut yaml_event_t,
        anchor: *const c_uchar,
        tag: *const c_uchar,
        implicit: c_int,
        style: c_uint,
    ) -> c_int;
    fn yaml_mapping_end_event_initialize(event: *mut yaml_event_t) -> c_int;
}

/// 失敗の理由は emitter の `problem` に入る。
struct Failed;
type Emitted = Result<(), Failed>;

struct Emitter(*mut yaml_emitter_t);

impl Emitter {
    unsafe fn emit(&self, init: impl FnOnce(*mut yaml_event_t) -> c_int) -> Emitted {
        let mut event = MaybeUninit::uninit();
        // イベントは成否によらず emitter が引き取って解放する。
        if init(event.as_mut_ptr()) != 0 && yaml_emitter_emit(self.0, event.as_mut_ptr()) != 0 {
            Ok(())
        } else {
            Err(Failed)
        }
    }

    unsafe fn sequence(&self, items: impl FnOnce() -> Emitted) -> Emitted {
        self.emit(|event| {
            yaml_sequence_start_event_initialize(event, null(), null(), 1, YAML_FLOW_SEQUENCE_STYLE)
        })?;
        items()?;
        self.emit(|event| yaml_sequence_end_event_initialize(event))
    }

    unsafe fn mapping(&self, entries: impl FnOnce() -> Emitted) -> Emitted {
        self.emit(|event| {
            yaml_mapping_start_event_initialize(event, null(), null(), 1, YAML_FLOW_MAPPING_STYLE)
        })?;
        entries()?;
        self.emit(|event| yaml_mapping_end_event_initialize(event))
    }

    unsafe fn quoted(&self, text: *const c_char, length: usize) -> Emitted {
        self.emit(|event| {
            yaml_scalar_event_initialize(
                event,
                null(),
                null(),
                text.cast(),
                length as c_int,
                0,
                1,
                YAML_DOUBLE_QUOTED_SCALAR_STYLE,
            )
        })
    }

    unsafe fn key(&self, key: &CStr) -> Emitted {
        self.quoted(key.as_ptr(), key.count_bytes())
    }

    unsafe fn string(&self, value: &rosidl_runtime_c__String) -> Emitted {
        self.quoted(value.data, value.size)
    }

    unsafe fn integer(&self, value: u64) -> Emitted {
        // u64 は最長20桁なので、終端を含めて必ず収まる。
        let mut digits = [0 as c_char; 21];
        let length = libc::snprintf(digits.as_mut_ptr(), digits.len(), c"%lu".as_ptr(), value);
        self.emit(|event| {
            yaml_scalar_event_initialize(
                event,
                null(),
                null(),
                digits.as_ptr().cast(),
                length,
                1,
                0,
                YAML_PLAIN_SCALAR_STYLE,
            )
        })
    }

    unsafe fn field(&self, field: *const type_description_interfaces__msg__Field) -> Emitted {
        self.mapping(|| {
            self.key(c"name")?;
            self.string(&(*field).name)?;
            self.key(c"type")?;
            let field_type = &(*field).r#type;
            self.mapping(|| {
                self.key(c"type_id")?;
                self.integer(field_type.type_id.into())?;
                self.key(c"capacity")?;
                self.integer(field_type.capacity)?;
                self.key(c"string_capacity")?;
                self.integer(field_type.string_capacity)?;
                self.key(c"nested_type_name")?;
                self.string(&field_type.nested_type_name)
            })
        })
    }

    unsafe fn individual(
        &self,
        individual: *const type_description_interfaces__msg__IndividualTypeDescription,
    ) -> Emitted {
        self.mapping(|| {
            self.key(c"type_name")?;
            self.string(&(*individual).type_name)?;
            self.key(c"fields")?;
            let fields = &(*individual).fields;
            self.sequence(|| (0..fields.size).try_for_each(|i| self.field(fields.data.add(i))))
        })
    }

    unsafe fn document(
        &self,
        description: *const type_description_interfaces__msg__TypeDescription,
    ) -> Emitted {
        let none = core::ptr::null_mut();
        self.emit(|event| yaml_stream_start_event_initialize(event, YAML_UTF8_ENCODING))?;
        self.emit(|event| yaml_document_start_event_initialize(event, none, none, none, 1))?;
        self.mapping(|| {
            self.key(c"type_description")?;
            self.individual(&raw const (*description).type_description)?;
            self.key(c"referenced_type_descriptions")?;
            let referenced = &(*description).referenced_type_descriptions;
            self.sequence(|| {
                (0..referenced.size).try_for_each(|i| self.individual(referenced.data.add(i)))
            })
        })?;
        self.emit(|event| yaml_document_end_event_initialize(event, 1))?;
        self.emit(|event| yaml_stream_end_event_initialize(event))
    }
}

unsafe extern "C-unwind" fn append(
    output: *mut c_void,
    buffer: *mut c_uchar,
    size: usize,
) -> c_int {
    let ret = rcutils_char_array_strncat(output.cast(), buffer.cast_const().cast(), size);
    (ret == RCUTILS_RET_OK).into()
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_type_description_to_hashable_json(
    type_description: *const type_description_interfaces__msg__TypeDescription,
    output_repr: *mut rcutils_char_array_t,
) -> rcl_ret_t {
    check_arg!(type_description, RCL_RET_INVALID_ARGUMENT);
    check_arg!(output_repr, RCL_RET_INVALID_ARGUMENT);

    let mut storage = MaybeUninit::<yaml_emitter_t>::zeroed();
    let emitter = storage.as_mut_ptr();
    let mut emitted = Err(Failed);
    if yaml_emitter_initialize(emitter) != 0 {
        // 幅の制限による改行と、末尾の改行（無効な改行の種類を渡すと出ない）を抑える。
        yaml_emitter_set_width(emitter, -1);
        yaml_emitter_set_break(emitter, -1);
        yaml_emitter_set_output(emitter, append, output_repr.cast());
        emitted = Emitter(emitter).document(type_description);
    }
    if emitted.is_err() {
        // イベントを作る段階の失敗（不正なUTF-8、メモリ不足）では `problem` が入らない。
        if (*emitter).problem.is_null() {
            set_error!(c"failed to convert the type description to JSON");
        } else {
            set_error!(CStr::from_ptr((*emitter).problem));
        }
    }
    yaml_emitter_delete(emitter);
    if emitted.is_ok() { RCL_RET_OK } else { RCL_RET_ERROR }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_calculate_type_hash(
    type_description: *const type_description_interfaces__msg__TypeDescription,
    output_hash: *mut rosidl_type_hash_t,
) -> rcl_ret_t {
    check_arg!(type_description, RCL_RET_INVALID_ARGUMENT);
    check_arg!(output_hash, RCL_RET_INVALID_ARGUMENT);

    let allocator = rcutils_get_default_allocator();
    let mut json = rcutils_get_zero_initialized_char_array();
    let ret = rcutils_char_array_init(&mut json, 0, &allocator);
    if ret != RCUTILS_RET_OK {
        return rcl_convert_rcutils_ret_to_rcl_ret(ret);
    }

    (*output_hash).version = 1;
    let ret = rcl_type_description_to_hashable_json(type_description, &mut json);
    if ret == RCL_RET_OK {
        let mut context = MaybeUninit::uninit();
        rcutils_sha256_init(context.as_mut_ptr());
        // 末尾のNULはハッシュに含めない。
        let length = json.buffer_length.saturating_sub(1);
        rcutils_sha256_update(context.as_mut_ptr(), json.buffer.cast(), length);
        rcutils_sha256_final(context.as_mut_ptr(), (&raw mut (*output_hash).value).cast());
    }
    let fini_ret = rcutils_char_array_fini(&mut json);
    // 変換に失敗したら、計算していないハッシュを成功として返さない。
    if ret != RCL_RET_OK { ret } else { rcl_convert_rcutils_ret_to_rcl_ret(fini_ret) }
}
