//! `impl/parse.h`：libyaml のイベント列を [`rcl_params_t`] に積む
use core::ffi::{CStr, c_char, c_uint, c_void};
use core::ptr::{null, null_mut};
use ros2_abi::rcl_yaml_param_parser::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{
    check_allocator, check_arg, check_null_msg, set_error, set_error_fmt, write_stderr,
};

use crate::arrays::resize;
use crate::libyaml::*;
use crate::name_index::NameIndex;
use crate::namespace::*;
use crate::node_params::{node_params_init, node_params_reallocate};
use crate::parser::rcl_yaml_node_struct_reallocate;
use crate::value::{Value, interpret, is_supported_tag};
use crate::variant::{free_array, free_string_array};
use crate::*;

pub type yaml_map_lvl_t = c_uint;
const MAP_UNINIT_LVL: yaml_map_lvl_t = 0;
const MAP_NODE_NAME_LVL: yaml_map_lvl_t = 1;
const MAP_PARAMS_LVL: yaml_map_lvl_t = 2;

/// 読んでいる途中の列。`array` は書き込み先の配列で、`capacity` はその実際の確保数。
struct Sequence {
    kind: data_types_t,
    array: *const c_void,
    capacity: usize,
}

impl Sequence {
    const fn new(kind: data_types_t) -> Self {
        Self { kind, array: null(), capacity: 0 }
    }

    /// `array` にもう1要素入るようにする。上流は1要素ごとに全体を写すので、長い列で二乗になる。
    unsafe fn reserve<T>(
        &mut self,
        array: *const c_void,
        values: &mut *mut T,
        size: usize,
        allocator: &rcutils_allocator_t,
    ) -> rcutils_ret_t {
        if self.array != array {
            self.array = array;
            self.capacity = if values.is_null() { 0 } else { size };
        }
        if size < self.capacity {
            return RCUTILS_RET_OK;
        }
        let capacity = self.capacity.saturating_mul(2).max(4);
        if !resize(values, capacity, allocator) {
            write_stderr!(c"Error allocating mem\n");
            return RCUTILS_RET_BAD_ALLOC;
        }
        self.capacity = capacity;
        RCUTILS_RET_OK
    }

    /// 余分に取った分を返す。縮められなくても中身は正しいので、失敗は無視する。
    unsafe fn finish(&mut self, allocator: &rcutils_allocator_t) {
        unsafe fn shrink<T>(
            values: &mut *mut T,
            size: usize,
            capacity: usize,
            allocator: &rcutils_allocator_t,
        ) {
            if size != 0 && size < capacity {
                resize(values, size, allocator);
            }
        }
        if !self.array.is_null() {
            let (array, capacity) = (self.array.cast_mut(), self.capacity);
            match self.kind {
                DATA_TYPE_BOOL => {
                    let array = &mut *array.cast::<rcl_bool_array_t>();
                    shrink(&mut array.values, array.size, capacity, allocator);
                }
                DATA_TYPE_INT64 => {
                    let array = &mut *array.cast::<rcl_int64_array_t>();
                    shrink(&mut array.values, array.size, capacity, allocator);
                }
                DATA_TYPE_DOUBLE => {
                    let array = &mut *array.cast::<rcl_double_array_t>();
                    shrink(&mut array.values, array.size, capacity, allocator);
                }
                DATA_TYPE_STRING => {
                    let array = &mut *array.cast::<rcutils_string_array_t>();
                    shrink(&mut array.data, array.size, capacity, allocator);
                }
                _ => {}
            }
        }
        *self = Self::new(DATA_TYPE_UNKNOWN);
    }

    /// 列の型を確かめる。最初の要素なら `true` を返し、呼び出し側が配列を作り直す。
    unsafe fn accept(
        &mut self,
        kind: data_types_t,
        kind_name: &CStr,
        line: c_uint,
    ) -> Result<bool, rcutils_ret_t> {
        if self.kind == DATA_TYPE_UNKNOWN {
            self.kind = kind;
            return Ok(true);
        }
        if self.kind != kind {
            set_error_fmt!(
                c"Sequence should be of same type. Value type '%s' do not belong at line_num %d",
                kind_name.as_ptr(),
                line
            );
            return Err(RCUTILS_RET_ERROR);
        }
        Ok(false)
    }
}

unsafe fn new_array<A>(
    slot: &mut *mut A,
    empty: A,
    allocator: &rcutils_allocator_t,
) -> rcutils_ret_t {
    *slot = allocator.zalloc(1, size_of::<A>()).cast();
    if slot.is_null() {
        write_stderr!(c"Error allocating mem\n");
        return RCUTILS_RET_BAD_ALLOC;
    }
    slot.write(empty);
    RCUTILS_RET_OK
}

unsafe fn push<T>(
    slot: &mut *mut rcl_array<T>,
    value: T,
    kind: (data_types_t, &CStr),
    sequence: &mut Sequence,
    allocator: &rcutils_allocator_t,
    line: c_uint,
) -> rcutils_ret_t {
    match sequence.accept(kind.0, kind.1, line) {
        Err(ret) => return ret,
        Ok(false) => {}
        Ok(true) => {
            free_array(slot, allocator);
            let ret = new_array(slot, rcl_array { values: null_mut(), size: 0 }, allocator);
            if ret != RCUTILS_RET_OK {
                return ret;
            }
        }
    }
    let val_array = *slot;
    check_arg!(val_array, RCUTILS_RET_INVALID_ARGUMENT);
    let array = &mut *val_array;
    let ret = sequence.reserve(val_array.cast(), &mut array.values, array.size, allocator);
    if ret == RCUTILS_RET_OK {
        array.values.add(array.size).write(value);
        array.size += 1;
    }
    ret
}

/// 失敗したら `value` は呼び出し側が解放する。
unsafe fn push_string(
    slot: &mut *mut rcutils_string_array_t,
    value: *mut c_char,
    sequence: &mut Sequence,
    allocator: &rcutils_allocator_t,
    line: c_uint,
) -> rcutils_ret_t {
    match sequence.accept(DATA_TYPE_STRING, c"string", line) {
        Err(ret) => return ret,
        Ok(false) => {}
        Ok(true) => {
            free_string_array(slot, allocator);
            let empty = rcutils_string_array_t { size: 0, data: null_mut(), allocator: *allocator };
            let ret = new_array(slot, empty, allocator);
            if ret != RCUTILS_RET_OK {
                return ret;
            }
        }
    }
    let val_array = *slot;
    check_arg!(val_array, RCUTILS_RET_INVALID_ARGUMENT);
    let array = &mut *val_array;
    let ret = sequence.reserve(val_array.cast(), &mut array.data, array.size, allocator);
    if ret == RCUTILS_RET_OK {
        array.data.add(array.size).write(value);
        array.size += 1;
    }
    ret
}

unsafe fn value_without_key(line: c_uint) -> rcutils_ret_t {
    set_error_fmt!(c"Cannot have a value before %s at line %d", PARAMS_KEY.as_ptr(), line);
    RCUTILS_RET_ERROR
}

/// `parameter_idx` が `None` なら、まだキーを読んでいない。
unsafe fn store_value(
    event: &yaml_event_t,
    is_seq: bool,
    node_idx: usize,
    parameter_idx: Option<usize>,
    sequence: &mut Sequence,
    params: &mut rcl_params_t,
) -> rcutils_ret_t {
    let allocator = &params.allocator;
    let scalar = &event.scalar;
    let (value, tag, line) = (text(scalar), scalar.tag.cast::<c_char>(), event.line());
    check_null_msg!(value, c"event argument has no value", RCUTILS_RET_INVALID_ARGUMENT);
    let quoted = scalar.style == YAML_SINGLE_QUOTED_SCALAR_STYLE
        || scalar.style == YAML_DOUBLE_QUOTED_SCALAR_STYLE;
    if !quoted && scalar.length == 0 {
        set_error_fmt!(c"No value at line %d", line);
        return RCUTILS_RET_ERROR;
    }
    let Some(parameter_idx) = parameter_idx else {
        return value_without_key(line);
    };
    let values = (*params.params.add(node_idx)).parameter_values;
    check_null_msg!(values, c"Internal error: Invalid mem", RCUTILS_RET_BAD_ALLOC);
    if !tag.is_null() && !is_supported_tag(tag) {
        set_error_fmt!(c"Unsupport tag \"%s\" at line %d", tag, line);
        return RCUTILS_RET_ERROR;
    }
    let parsing_failed = || {
        set_error_fmt!(c"Error parsing value %s at line %d", value, line);
        RCUTILS_RET_ERROR
    };
    let Some(parsed) = interpret(value, scalar.style, tag, allocator) else {
        return parsing_failed();
    };
    let out = &mut *values.add(parameter_idx);

    if is_seq {
        return match parsed {
            Value::Bool(value) => {
                let slot = &mut out.bool_array_value;
                push(slot, value, (DATA_TYPE_BOOL, c"bool"), sequence, allocator, line)
            }
            Value::Int(value) => {
                let slot = &mut out.integer_array_value;
                push(slot, value, (DATA_TYPE_INT64, c"integer"), sequence, allocator, line)
            }
            Value::Double(value) => {
                let slot = &mut out.double_array_value;
                push(slot, value, (DATA_TYPE_DOUBLE, c"double"), sequence, allocator, line)
            }
            Value::String(value) => {
                let slot = &mut out.string_array_value;
                let ret = push_string(slot, value, sequence, allocator, line);
                if ret != RCUTILS_RET_OK {
                    allocator.free(value.cast());
                }
                ret
            }
            Value::Bytes(bytes) => {
                allocator.free(bytes.values.cast());
                set_error_fmt!(
                    c"Byte array must be encoded as a base64 string, not a sequence, cannot parse value %s at line %d\n",
                    value,
                    line
                );
                RCUTILS_RET_ERROR
            }
        };
    }

    let kind = parsed.data_type();
    let boxed = parsed.into_boxed(allocator);
    if boxed.is_null() {
        return parsing_failed();
    }
    unsafe fn replace<T>(slot: &mut *mut T, new: *mut c_void, allocator: &rcutils_allocator_t) {
        allocator.free((*slot).cast());
        *slot = new.cast();
    }
    match kind {
        DATA_TYPE_BOOL => replace(&mut out.bool_value, boxed, allocator),
        DATA_TYPE_INT64 => replace(&mut out.integer_value, boxed, allocator),
        DATA_TYPE_DOUBLE => replace(&mut out.double_value, boxed, allocator),
        DATA_TYPE_STRING => replace(&mut out.string_value, boxed, allocator),
        _ => {
            free_array(&mut out.byte_array_value, allocator);
            out.byte_array_value = boxed.cast();
        }
    }
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn parse_value(
    event: yaml_event_t,
    is_seq: bool,
    node_idx: usize,
    parameter_idx: usize,
    seq_data_type: *mut data_types_t,
    params_st: *mut rcl_params_t,
) -> rcutils_ret_t {
    check_arg!(seq_data_type, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(params_st, RCUTILS_RET_INVALID_ARGUMENT);
    let params = &mut *params_st;
    check_allocator!(&params.allocator, c"invalid allocator", RCUTILS_RET_INVALID_ARGUMENT);
    if params.num_nodes == 0 {
        set_error!(c"No node to update");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    let mut sequence = Sequence::new(*seq_data_type);
    let ret = store_value(&event, is_seq, node_idx, Some(parameter_idx), &mut sequence, params);
    *seq_data_type = sequence.kind;
    ret
}

unsafe fn validate_namespace(namespace: *const c_char) -> rcutils_ret_t {
    let mut result = 0;
    if rmw_validate_namespace(namespace, &mut result, null_mut()) != RMW_RET_OK {
        propagate_error();
        return RCUTILS_RET_ERROR;
    }
    if result != RMW_NAMESPACE_VALID {
        set_error_ptr(rmw_namespace_validation_result_string(result), line!());
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    RCUTILS_RET_OK
}

unsafe fn validate_node_name(name: *const c_char) -> rcutils_ret_t {
    let mut result = 0;
    if rmw_validate_node_name(name, &mut result, null_mut()) != RMW_RET_OK {
        propagate_error();
        return RCUTILS_RET_ERROR;
    }
    if result != RMW_NODE_NAME_VALID {
        set_error_ptr(rmw_node_name_validation_result_string(result), line!());
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    RCUTILS_RET_OK
}

unsafe fn set_error_ptr(message: *const c_char, line: u32) {
    rcutils_set_error_state(message, concat!(file!(), "\0").as_ptr().cast(), line as usize);
}

unsafe fn propagate_error() {
    let message = rcutils_get_error_string();
    set_error_ptr(message.str.as_ptr(), line!());
}

/// `名前空間/ノード名` を確かめる。要素ごとの `*` と `**` は許す。
unsafe fn validate_name(name: &CStr, allocator: &rcutils_allocator_t) -> rcutils_ret_t {
    let bytes = name.to_bytes();
    if bytes == b"/**" || bytes == b"/*" {
        return RCUTILS_RET_OK;
    }
    if !bytes.contains(&b'/') {
        return if bytes == b"*" || bytes == b"**" {
            RCUTILS_RET_OK
        } else {
            validate_node_name(name.as_ptr())
        };
    }
    // 要素ごとにNULで区切って検査関数へ渡すため、`/` 始まりの写しを作って書き換える。
    let prefix = usize::from(bytes[0] != b'/');
    let len = bytes.len() + prefix;
    let copy = allocator.alloc(len + 1).cast::<u8>();
    if copy.is_null() {
        return RCUTILS_RET_BAD_ALLOC;
    }
    *copy = b'/';
    core::ptr::copy_nonoverlapping(name.as_ptr().cast(), copy.add(prefix), bytes.len() + 1);
    let ret = validate_absolute_name(core::slice::from_raw_parts_mut(copy, len + 1));
    allocator.free(copy.cast());
    ret
}

/// `path` は `/` で始まりNULで終わる。中身は検査のために書き換える。
unsafe fn validate_absolute_name(path: &mut [u8]) -> rcutils_ret_t {
    let last = path.iter().rposition(|&byte| byte == b'/').unwrap_or(0);
    if last == 0 {
        let ret = validate_namespace(c"/".as_ptr());
        if ret != RCUTILS_RET_OK {
            return ret;
        }
    }
    let mut start = 0;
    while start < last {
        let end = (start + 1..=last).find(|&at| path.get(at) == Some(&b'/')).unwrap_or(last);
        if end == start + 1 {
            set_error_fmt!(
                c"%.*s contains repeated forward slash",
                last as core::ffi::c_int + 1,
                path.as_ptr().cast::<c_char>()
            );
            return RCUTILS_RET_INVALID_ARGUMENT;
        }
        let element = path.get(start..end).unwrap_or_default();
        if element != b"/**" && element != b"/*" {
            // `end` の '/' を一時的に終端に置き換えて、`start` からの1要素だけを渡す。
            let element = path.as_mut_ptr().add(start);
            *element.add(end - start) = 0;
            let ret = validate_namespace(element.cast());
            *element.add(end - start) = b'/';
            if ret != RCUTILS_RET_OK {
                return ret;
            }
        }
        start = end;
    }
    let node_name = &path[last + 1..];
    if node_name == b"*\0" || node_name == b"**\0" {
        return RCUTILS_RET_OK;
    }
    validate_node_name(node_name.as_ptr().cast())
}

/// `name` の所有権を受け取り、新しいパラメータとして末尾に足す。失敗したら `name` は解放する。
unsafe fn append_parameter(
    node: &mut rcl_node_params_t,
    name: *mut c_char,
    allocator: &rcutils_allocator_t,
) -> Result<usize, rcutils_ret_t> {
    if name.is_null() {
        return Err(RCUTILS_RET_BAD_ALLOC);
    }
    if node.num_params >= node.capacity_params
        && node_params_reallocate(node, node.capacity_params.saturating_mul(2), *allocator)
            != RCUTILS_RET_OK
    {
        allocator.free(name.cast());
        return Err(RCUTILS_RET_BAD_ALLOC);
    }
    let index = node.num_params;
    let slot = &mut *node.parameter_names.add(index);
    allocator.free((*slot).cast());
    *slot = name;
    node.num_params += 1;
    Ok(index)
}

/// `value` をパラメータ名として登録し、その添字を返す。`prefix` は `group.` の `group` の部分。
unsafe fn register_parameter(
    node_idx: usize,
    prefix: *const c_char,
    value: *const c_char,
    names: &mut NameIndex,
    params: &mut rcl_params_t,
) -> Result<usize, rcutils_ret_t> {
    let allocator = &params.allocator;
    let node = &mut *params.params.add(node_idx);
    let index = if prefix.is_null() {
        match names.find(node_idx, node, value) {
            Some(index) => return Ok(index),
            None => append_parameter(node, rcutils_strdup(value, *allocator), allocator)?,
        }
    } else {
        let (prefix_len, value_len) = (libc::strlen(prefix), libc::strlen(value));
        let name = allocator.alloc(prefix_len + value_len + 2).cast::<c_char>();
        if name.is_null() {
            return Err(RCUTILS_RET_BAD_ALLOC);
        }
        core::ptr::copy_nonoverlapping(prefix, name, prefix_len);
        *name.add(prefix_len) = b'.' as c_char;
        core::ptr::copy_nonoverlapping(value, name.add(prefix_len + 1), value_len + 1);
        // `group:` を読んだ時点では値つきのパラメータと区別できず `group` が登録されている。
        // 最初の子で、その場所を `group.子` に書き換えて使う。
        match names.find(node_idx, node, prefix) {
            Some(index) => {
                let slot = &mut *node.parameter_names.add(index);
                allocator.free((*slot).cast());
                *slot = name;
                index
            }
            None => append_parameter(node, name, allocator)?,
        }
    };
    names.insert(node_idx, node, index);
    Ok(index)
}

unsafe fn handle_key(
    event: &yaml_event_t,
    map_level: &mut yaml_map_lvl_t,
    is_new_map: *mut bool,
    node_idx: *mut usize,
    parameter_idx: *mut usize,
    ns_tracker: *mut namespace_tracker_t,
    names: &mut NameIndex,
    params: &mut rcl_params_t,
) -> rcutils_ret_t {
    let allocator = params.allocator;
    let (value, line) = (text(&event.scalar), event.line());
    check_null_msg!(value, c"event argument has no value", RCUTILS_RET_INVALID_ARGUMENT);
    if event.scalar.length == 0 {
        set_error_fmt!(c"No key at line %d", line);
        return RCUTILS_RET_ERROR;
    }
    match *map_level {
        MAP_UNINIT_LVL => {
            set_error_fmt!(c"Unintialized map level at line %d", line);
            RCUTILS_RET_ERROR
        }
        MAP_NODE_NAME_LVL => {
            // `ros__parameters` が現れるまではノードの名前空間が続く。
            if !CStr::from_ptr(value).to_bytes().starts_with(PARAMS_KEY.to_bytes()) {
                let ret = add_name_to_ns(ns_tracker, value, NS_TYPE_NODE, allocator);
                if ret != RCUTILS_RET_OK {
                    set_error_fmt!(c"Internal error adding node namespace at line %d", line);
                }
                return ret;
            }
            if (*ns_tracker).num_node_ns == 0 {
                set_error_fmt!(
                    c"There are no node names before %s at line %d",
                    PARAMS_KEY.as_ptr(),
                    line
                );
                return RCUTILS_RET_ERROR;
            }
            let node_name = (*ns_tracker).node_ns;
            let mut ret = validate_name(CStr::from_ptr(node_name), &allocator);
            if ret == RCUTILS_RET_OK {
                ret = find_node(node_name, params, node_idx);
            }
            if ret == RCUTILS_RET_OK {
                *map_level = MAP_PARAMS_LVL;
            }
            ret
        }
        MAP_PARAMS_LVL => {
            // 新しいマップの最初のキーなら、直前のキーは値ではなく名前空間だった。
            if *is_new_map {
                let node = &*params.params.add(*node_idx);
                let namespace = if *parameter_idx < node.capacity_params {
                    *node.parameter_names.add(*parameter_idx)
                } else {
                    null_mut()
                };
                if namespace.is_null() {
                    set_error_fmt!(c"Internal error creating param namespace at line %d", line);
                    return RCUTILS_RET_ERROR;
                }
                let depth = (*ns_tracker).num_parameter_ns + 1;
                if replace_ns(ns_tracker, namespace, depth, NS_TYPE_PARAM, allocator)
                    != RCUTILS_RET_OK
                {
                    set_error_fmt!(c"Internal error replacing namespace at line %d", line);
                    return RCUTILS_RET_ERROR;
                }
                *is_new_map = false;
            }
            match register_parameter(*node_idx, (*ns_tracker).parameter_ns, value, names, params) {
                Ok(index) => {
                    *parameter_idx = index;
                    RCUTILS_RET_OK
                }
                Err(ret) => ret,
            }
        }
        _ => RCUTILS_RET_OK,
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn parse_key(
    event: yaml_event_t,
    map_level: *mut yaml_map_lvl_t,
    is_new_map: *mut bool,
    node_idx: *mut usize,
    parameter_idx: *mut usize,
    ns_tracker: *mut namespace_tracker_t,
    params_st: *mut rcl_params_t,
) -> rcutils_ret_t {
    check_arg!(map_level, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(params_st, RCUTILS_RET_INVALID_ARGUMENT);
    let params = &mut *params_st;
    check_allocator!(&params.allocator, c"invalid allocator", RCUTILS_RET_INVALID_ARGUMENT);
    handle_key(
        &event,
        &mut *map_level,
        is_new_map,
        node_idx,
        parameter_idx,
        ns_tracker,
        &mut NameIndex::new(),
        params,
    )
}

struct FileState {
    is_key: bool,
    is_seq: bool,
    is_new_map: bool,
    /// 今の `ros__parameters` の下でキーを読んだか。読む前の値には入れる先がない。
    has_parameter: bool,
    map_level: yaml_map_lvl_t,
    map_depth: u32,
    node_idx: usize,
    parameter_idx: usize,
    sequence: Sequence,
    names: NameIndex,
}

impl FileState {
    /// 1イベントを処理する。エラー文は設定済みで返す。
    unsafe fn handle(
        &mut self,
        event: &yaml_event_t,
        ns_tracker: *mut namespace_tracker_t,
        params: &mut rcl_params_t,
    ) -> rcutils_ret_t {
        let line = event.line();
        let allocator = params.allocator;
        match event.r#type {
            YAML_SCALAR_EVENT if self.is_key => {
                let level = self.map_level;
                let ret = handle_key(
                    event,
                    &mut self.map_level,
                    &mut self.is_new_map,
                    &mut self.node_idx,
                    &mut self.parameter_idx,
                    ns_tracker,
                    &mut self.names,
                    params,
                );
                if ret != RCUTILS_RET_OK {
                    return ret;
                }
                self.has_parameter = level == MAP_PARAMS_LVL;
                self.is_key = false;
            }
            YAML_SCALAR_EVENT => {
                if self.map_level < MAP_PARAMS_LVL
                    || self.node_idx >= params.num_nodes
                    || (*params.params.add(self.node_idx)).num_params == 0
                {
                    return value_without_key(line);
                }
                let ret = store_value(
                    event,
                    self.is_seq,
                    self.node_idx,
                    // 上流はここで前のノードの添字を使い、配列の外に書き込むことがある。
                    self.has_parameter.then_some(self.parameter_idx),
                    &mut self.sequence,
                    params,
                );
                if ret != RCUTILS_RET_OK {
                    return ret;
                }
                if !self.is_seq {
                    self.is_key = true;
                }
            }
            YAML_SEQUENCE_START_EVENT => {
                if self.is_key {
                    set_error_fmt!(c"Sequences cannot be key at line %d", line);
                    return RCUTILS_RET_ERROR;
                }
                if self.map_level < MAP_PARAMS_LVL {
                    set_error_fmt!(
                        c"Sequences can only be values and not keys in params. Error at line %d\n",
                        line
                    );
                    return RCUTILS_RET_ERROR;
                }
                self.is_seq = true;
                self.sequence.finish(&allocator);
            }
            YAML_SEQUENCE_END_EVENT => {
                self.is_seq = false;
                self.is_key = true;
                self.sequence.finish(&allocator);
            }
            YAML_MAPPING_START_EVENT => {
                self.map_depth += 1;
                self.is_key = true;
                // `ros__parameters` 直下のマップは名前空間を作らない。
                self.is_new_map = !(self.map_level == MAP_PARAMS_LVL
                    && self.map_depth.wrapping_sub((*ns_tracker).num_node_ns) == 2);
            }
            YAML_MAPPING_END_EVENT => {
                let tracker = &*ns_tracker;
                if self.map_level == MAP_PARAMS_LVL && tracker.num_parameter_ns == 0 {
                    self.map_level = MAP_NODE_NAME_LVL;
                } else if self.map_level == MAP_PARAMS_LVL {
                    let ret = rem_name_from_ns(ns_tracker, NS_TYPE_PARAM, allocator);
                    if ret != RCUTILS_RET_OK {
                        set_error_fmt!(
                            c"Internal error removing parameter namespace at line %d",
                            line
                        );
                        return ret;
                    }
                } else if self.map_level == MAP_NODE_NAME_LVL
                    && self.map_depth == tracker.num_node_ns.wrapping_add(1)
                {
                    let ret = rem_name_from_ns(ns_tracker, NS_TYPE_NODE, allocator);
                    if ret != RCUTILS_RET_OK {
                        set_error_fmt!(c"Internal error removing node namespace at line %d", line);
                        return ret;
                    }
                }
                self.map_depth = self.map_depth.wrapping_sub(1);
            }
            YAML_ALIAS_EVENT => {
                set_error_fmt!(c"Will not support aliasing at line %d\n", line);
                return RCUTILS_RET_ERROR;
            }
            YAML_STREAM_START_EVENT
            | YAML_STREAM_END_EVENT
            | YAML_DOCUMENT_START_EVENT
            | YAML_DOCUMENT_END_EVENT => {}
            _ => {
                set_error_fmt!(c"Received an empty event at line %d", line);
                return RCUTILS_RET_ERROR;
            }
        }
        RCUTILS_RET_OK
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn parse_file_events(
    parser: *mut yaml_parser_t,
    ns_tracker: *mut namespace_tracker_t,
    params_st: *mut rcl_params_t,
) -> rcutils_ret_t {
    check_arg!(parser, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(params_st, RCUTILS_RET_INVALID_ARGUMENT);
    let params = &mut *params_st;
    check_allocator!(&params.allocator, c"invalid allocator", RCUTILS_RET_INVALID_ARGUMENT);
    let mut state = FileState {
        is_key: true,
        is_seq: false,
        is_new_map: false,
        has_parameter: false,
        map_level: MAP_NODE_NAME_LVL,
        map_depth: 0,
        node_idx: 0,
        parameter_idx: 0,
        sequence: Sequence::new(DATA_TYPE_UNKNOWN),
        names: NameIndex::new(),
    };
    let mut line = 0;
    loop {
        let mut event = core::mem::zeroed::<yaml_event_t>();
        if yaml_parser_parse(parser, &mut event) == 0 {
            set_error_fmt!(c"Error parsing a event near line %d", line);
            return RCUTILS_RET_ERROR;
        }
        line = event.line();
        let ret = state.handle(&event, ns_tracker, params);
        let done = event.r#type == YAML_STREAM_END_EVENT;
        yaml_event_delete(&mut event);
        if ret != RCUTILS_RET_OK || done {
            return ret;
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn parse_value_events(
    parser: *mut yaml_parser_t,
    node_idx: usize,
    parameter_idx: usize,
    params_st: *mut rcl_params_t,
) -> rcutils_ret_t {
    check_arg!(parser, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(params_st, RCUTILS_RET_INVALID_ARGUMENT);
    let params = &mut *params_st;
    check_allocator!(&params.allocator, c"invalid allocator", RCUTILS_RET_INVALID_ARGUMENT);
    if node_idx >= params.num_nodes {
        set_error!(c"No node to update");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    let allocator = params.allocator;
    let mut is_seq = false;
    let mut sequence = Sequence::new(DATA_TYPE_UNKNOWN);
    loop {
        let mut event = core::mem::zeroed::<yaml_event_t>();
        if yaml_parser_parse(parser, &mut event) == 0 {
            set_error!(c"Error parsing an event");
            return RCUTILS_RET_ERROR;
        }
        let mut ret = RCUTILS_RET_ERROR;
        match event.r#type {
            YAML_SCALAR_EVENT => {
                ret = store_value(
                    &event,
                    is_seq,
                    node_idx,
                    Some(parameter_idx),
                    &mut sequence,
                    params,
                );
            }
            YAML_SEQUENCE_START_EVENT | YAML_SEQUENCE_END_EVENT => {
                is_seq = event.r#type == YAML_SEQUENCE_START_EVENT;
                sequence.finish(&allocator);
                ret = RCUTILS_RET_OK;
            }
            YAML_STREAM_START_EVENT
            | YAML_STREAM_END_EVENT
            | YAML_DOCUMENT_START_EVENT
            | YAML_DOCUMENT_END_EVENT => ret = RCUTILS_RET_OK,
            YAML_ALIAS_EVENT => set_error!(c"Aliasing not supported"),
            YAML_MAPPING_START_EVENT | YAML_MAPPING_END_EVENT => {
                set_error!(c"Mapping not supported in value parsing")
            }
            _ => set_error!(c"Received an empty event"),
        }
        let done = event.r#type == YAML_STREAM_END_EVENT;
        yaml_event_delete(&mut event);
        if ret != RCUTILS_RET_OK || done {
            return ret;
        }
    }
}

/// 見つからなければ追加する。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn find_parameter(
    node_idx: usize,
    parameter_name: *const c_char,
    param_st: *mut rcl_params_t,
    parameter_idx: *mut usize,
) -> rcutils_ret_t {
    let params = &mut *param_st;
    match register_parameter(node_idx, null(), parameter_name, &mut NameIndex::new(), params) {
        Ok(index) => {
            *parameter_idx = index;
            RCUTILS_RET_OK
        }
        Err(ret) => ret,
    }
}

/// 見つからなければ追加する。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn find_node(
    node_name: *const c_char,
    param_st: *mut rcl_params_t,
    node_idx: *mut usize,
) -> rcutils_ret_t {
    let params = &mut *param_st;
    let name = CStr::from_ptr(node_name);
    let known =
        (0..params.num_nodes).find(|&index| CStr::from_ptr(*params.node_names.add(index)) == name);
    *node_idx = known.unwrap_or(params.num_nodes);
    if known.is_some() {
        return RCUTILS_RET_OK;
    }
    let allocator = params.allocator;
    if params.num_nodes >= params.capacity_nodes
        && rcl_yaml_node_struct_reallocate(
            params,
            params.capacity_nodes.saturating_mul(2),
            allocator,
        ) != RCUTILS_RET_OK
    {
        return RCUTILS_RET_BAD_ALLOC;
    }
    let index = params.num_nodes;
    let copy = rcutils_strdup(node_name, allocator);
    if copy.is_null() {
        return RCUTILS_RET_BAD_ALLOC;
    }
    let ret = node_params_init(params.params.add(index), allocator);
    if ret != RCUTILS_RET_OK {
        allocator.free(copy.cast());
        return ret;
    }
    *params.node_names.add(index) = copy;
    params.num_nodes += 1;
    RCUTILS_RET_OK
}
