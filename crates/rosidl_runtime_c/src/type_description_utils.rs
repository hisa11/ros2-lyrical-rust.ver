//! `type_description_utils.h`
//!
//! 名前から要素を引く表は `rcutils_hash_map_t`（キーは `char *`、値は要素へのポインタ）で、
//! 利用者にもそのまま渡る。表のキーと値は元のシーケンスの中を指すので、表がある間は元を動かさない。
use core::ffi::{CStr, c_char, c_int, c_void};
use core::marker::PhantomData;
use core::ptr::null_mut;
use ros2_abi::rcutils::*;
use ros2_abi::rosidl::{
    rosidl_message_sequence as Sequence, rosidl_runtime_c__String,
    rosidl_runtime_c__type_description__Field as Field,
    rosidl_runtime_c__type_description__IndividualTypeDescription as IndividualTypeDescription,
    rosidl_runtime_c__type_description__TypeDescription as TypeDescription,
};
use ros2_abi::{
    check_allocator, check_arg, check_null_msg, set_error, set_error_fmt, write_stderr,
};

use crate::element::{
    AppendError, Element, allocate_zeroed, default_allocator, destroy, sequence_append,
    sequence_reserve,
};
use crate::string::assignn;

type Compare = unsafe extern "C-unwind" fn(*const c_void, *const c_void) -> c_int;

unsafe extern "C-unwind" {
    fn rcutils_hash_map_init(
        hash_map: *mut rcutils_hash_map_t,
        initial_capacity: usize,
        key_size: usize,
        data_size: usize,
        key_hashing_func: rcutils_hash_map_key_hasher_t,
        key_cmp_func: rcutils_hash_map_key_cmp_t,
        allocator: *const rcutils_allocator_t,
    ) -> rcutils_ret_t;
    fn rcutils_hash_map_fini(hash_map: *mut rcutils_hash_map_t) -> rcutils_ret_t;
    fn rcutils_hash_map_get_size(
        hash_map: *const rcutils_hash_map_t,
        size: *mut usize,
    ) -> rcutils_ret_t;
    fn rcutils_hash_map_set(
        hash_map: *mut rcutils_hash_map_t,
        key: *const c_void,
        value: *const c_void,
    ) -> rcutils_ret_t;
    fn rcutils_hash_map_key_exists(hash_map: *const rcutils_hash_map_t, key: *const c_void)
    -> bool;
    fn rcutils_hash_map_get(
        hash_map: *const rcutils_hash_map_t,
        key: *const c_void,
        data: *mut c_void,
    ) -> rcutils_ret_t;
    fn rcutils_hash_map_get_next_key_and_data(
        hash_map: *const rcutils_hash_map_t,
        previous_key: *const c_void,
        key: *mut c_void,
        data: *mut c_void,
    ) -> rcutils_ret_t;
    fn rcutils_hash_map_string_hash_func(key_str: *const c_void) -> usize;
    fn rcutils_hash_map_string_cmp_func(val1: *const c_void, val2: *const c_void) -> c_int;
    fn rcutils_qsort(
        ptr: *mut c_void,
        count: usize,
        size: usize,
        comp: Option<Compare>,
    ) -> rcutils_ret_t;
    fn rcutils_repl_str(
        str: *const c_char,
        from: *const c_char,
        to: *const c_char,
        allocator: *const rcutils_allocator_t,
    ) -> *mut c_char;
}

/// `ROSIDL_RUNTIME_C_TYPE_DESCRIPTION_UTILS_SEQUENCE_TYPE_ID_MASK`。配列やシーケンスの型IDは、
/// 要素の型IDにこの倍数を足したもの。
const SEQUENCE_TYPE_ID_MASK: u8 = 48;
const NOT_SET: u8 = 0;
const NESTED_TYPE: u8 = 1;

unsafe fn element_type_id(field: *const Field) -> u8 {
    (*field).r#type.type_id % SEQUENCE_TYPE_ID_MASK
}

/// 直前のエラー文を最後の `%s` に入れた、新しいエラー文に置き換える。
macro_rules! wrap_error {
    ($format:expr $(, $arg:expr)*) => {{
        let cause = rcutils_get_error_string();
        rcutils_reset_error();
        set_error_fmt!($format $(, $arg)*, cause.str.as_ptr());
    }};
}

#[unsafe(no_mangle)]
pub extern "C-unwind" fn next_power_of_two(v: usize) -> usize {
    v.checked_next_power_of_two().unwrap_or(1)
}

/// 所有している表。破棄時に解放する。
struct NameMap<T> {
    map: *mut rcutils_hash_map_t,
    allocator: rcutils_allocator_t,
    value: PhantomData<*mut T>,
}

enum NewMapError {
    Allocate,
    /// rcutils がエラー文を設定済み。
    Init(rcutils_ret_t),
}

impl<T> NameMap<T> {
    unsafe fn new(count: usize, allocator: &rcutils_allocator_t) -> Result<Self, NewMapError> {
        let map = allocator.alloc(size_of::<rcutils_hash_map_t>()).cast::<rcutils_hash_map_t>();
        if map.is_null() {
            return Err(NewMapError::Allocate);
        }
        map.write(rcutils_hash_map_t { r#impl: null_mut() });
        let ret = rcutils_hash_map_init(
            map,
            next_power_of_two(count),
            size_of::<*mut c_char>(),
            size_of::<*mut T>(),
            Some(rcutils_hash_map_string_hash_func),
            Some(rcutils_hash_map_string_cmp_func),
            allocator,
        );
        if ret != RCUTILS_RET_OK {
            allocator.free(map.cast());
            return Err(NewMapError::Init(ret));
        }
        Ok(Self { map, allocator: *allocator, value: PhantomData })
    }

    unsafe fn len(&self) -> usize {
        let mut size = 0;
        rcutils_hash_map_get_size(self.map, &raw mut size);
        size
    }

    /// 所有権を呼び出し側に渡す。
    fn into_raw(self) -> *mut rcutils_hash_map_t {
        core::mem::ManuallyDrop::new(self).map
    }
}

impl<T> Drop for NameMap<T> {
    fn drop(&mut self) {
        // SAFETY: `new` で初期化した表で、所有しているのは自分だけ。
        unsafe {
            if rcutils_hash_map_fini(self.map) != RCUTILS_RET_OK {
                write_stderr!(c"While handling another error, failed to finalize hash map");
            }
            self.allocator.free(self.map.cast());
        }
    }
}

unsafe fn map_set<T>(
    map: *mut rcutils_hash_map_t,
    name: *const rosidl_runtime_c__String,
    value: *mut T,
) -> rcutils_ret_t {
    rcutils_hash_map_set(map, (&raw const (*name).data).cast(), (&raw const value).cast())
}

unsafe fn map_get<T>(
    map: *const rcutils_hash_map_t,
    name: *const rosidl_runtime_c__String,
    value: *mut *mut T,
) -> rcutils_ret_t {
    rcutils_hash_map_get(map, (&raw const (*name).data).cast(), value.cast())
}

/// 表の全項目を、表の反復順にたどる。
struct Entries<T> {
    map: *const rcutils_hash_map_t,
    key: *mut c_char,
    value: PhantomData<*mut T>,
}

impl<T> Entries<T> {
    /// 使い終わるまで、表とキーの文字列を変えてはならない。
    unsafe fn new(map: *const rcutils_hash_map_t) -> Self {
        Self { map, key: null_mut(), value: PhantomData }
    }
}

impl<T> Iterator for Entries<T> {
    type Item = (*mut c_char, *mut T);

    fn next(&mut self) -> Option<Self::Item> {
        let previous = self.key;
        let mut value = null_mut::<T>();
        // SAFETY: `new` の前提。キーがnullの項目は作られないので、nullは「先頭から」を表せる。
        let ret = unsafe {
            rcutils_hash_map_get_next_key_and_data(
                self.map,
                if previous.is_null() { null_mut() } else { (&raw const previous).cast() },
                (&raw mut self.key).cast(),
                (&raw mut value).cast(),
            )
        };
        (ret == RCUTILS_RET_OK).then_some((self.key, value))
    }
}

/// `name` を持つ最初の要素を探す。
unsafe fn find<T>(
    sequence: *const Sequence<T>,
    name: *const c_char,
    name_of: impl Fn(*mut T) -> *const c_char,
) -> Option<*mut T> {
    (0..(*sequence).size)
        .map(|i| (*sequence).data.add(i))
        .find(|&item| libc::strcmp(name_of(item), name) == 0)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_find_field(
    fields: *const Sequence<Field>,
    name: *const c_char,
    field: *mut *mut Field,
) -> rcutils_ret_t {
    check_arg!(fields, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(name, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(field, RCUTILS_RET_INVALID_ARGUMENT);
    if !(*field).is_null() {
        set_error!(c"'field' output argument is not pointing to null");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    let Some(found) = find(fields, name, |item| (*item).name.data) else {
        set_error_fmt!(c"Could not find field: %s", name);
        return RCUTILS_RET_NOT_FOUND;
    };
    *field = found;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_find_referenced_type_description(
    referenced_types: *const Sequence<IndividualTypeDescription>,
    type_name: *const c_char,
    referenced_type: *mut *mut IndividualTypeDescription,
) -> rcutils_ret_t {
    check_arg!(referenced_types, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(type_name, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(referenced_type, RCUTILS_RET_INVALID_ARGUMENT);
    if !(*referenced_type).is_null() {
        set_error!(c"'referenced_type' output argument is not pointing to null");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    let Some(found) = find(referenced_types, type_name, |item| (*item).type_name.data) else {
        set_error_fmt!(c"Could not find referenced type description: %s", type_name);
        return RCUTILS_RET_NOT_FOUND;
    };
    *referenced_type = found;
    RCUTILS_RET_OK
}

/// 名前が重なるフィールドは後のものが残る。
unsafe fn field_map(
    description: *const IndividualTypeDescription,
    allocator: &rcutils_allocator_t,
) -> Result<NameMap<Field>, rcutils_ret_t> {
    let fields = (*description).fields;
    let map = match NameMap::<Field>::new(fields.size, allocator) {
        Ok(map) => map,
        Err(NewMapError::Allocate) => {
            set_error!(c"Could not allocate output hash map");
            return Err(RCUTILS_RET_BAD_ALLOC);
        }
        Err(NewMapError::Init(ret)) => {
            wrap_error!(c"Could not init hash map:\n%s");
            return Err(ret);
        }
    };
    for i in 0..fields.size {
        let field = fields.data.add(i);
        let ret = map_set(map.map, &raw const (*field).name, field);
        if ret != RCUTILS_RET_OK {
            wrap_error!(c"Could not set hash map entry for field: %s:\n%s", (*field).name.data);
            return Err(ret);
        }
    }
    Ok(map)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_get_field_map(
    individual_description: *const IndividualTypeDescription,
    allocator: *const rcutils_allocator_t,
    hash_map: *mut *mut rcutils_hash_map_t,
) -> rcutils_ret_t {
    check_arg!(individual_description, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(allocator, RCUTILS_RET_INVALID_ARGUMENT);
    check_allocator!(allocator, c"allocator is invalid", RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(hash_map, RCUTILS_RET_INVALID_ARGUMENT);
    if !(*hash_map).is_null() {
        set_error!(c"'hash_map' output argument is not pointing to null");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    match field_map(individual_description, &*allocator) {
        Ok(map) => *hash_map = map.into_raw(),
        Err(ret) => return ret,
    }
    RCUTILS_RET_OK
}

/// 同じ内容の重複は許す。同じ名前で内容が違えば、どちらを使うべきか決められないのでエラー。
unsafe fn referenced_type_map(
    referenced_types: *const Sequence<IndividualTypeDescription>,
    allocator: &rcutils_allocator_t,
) -> Result<NameMap<IndividualTypeDescription>, rcutils_ret_t> {
    let Sequence { data, size, .. } = *referenced_types;
    let map = match NameMap::<IndividualTypeDescription>::new(size, allocator) {
        Ok(map) => map,
        Err(NewMapError::Allocate) => {
            set_error!(c"Could not allocate output hash map");
            return Err(RCUTILS_RET_BAD_ALLOC);
        }
        Err(NewMapError::Init(ret)) => {
            set_error!(c"Could not init hash map");
            return Err(ret);
        }
    };
    for i in 0..size {
        let description = data.add(i);
        let name = &raw const (*description).type_name;
        let mut stored = null_mut::<IndividualTypeDescription>();
        if map_get(map.map, name, &raw mut stored) == RCUTILS_RET_OK
            && !Element::are_equal(description, stored)
        {
            set_error!(
                c"Passed referenced IndividualTypeDescriptions has non-identical duplicate types"
            );
            return Err(RCUTILS_RET_INVALID_ARGUMENT);
        }
        let ret = map_set(map.map, name, description);
        if ret != RCUTILS_RET_OK {
            set_error_fmt!(c"Could not set hash map entry for referenced type: %s", (*name).data);
            return Err(ret);
        }
    }
    Ok(map)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_get_referenced_type_description_map(
    referenced_types: *const Sequence<IndividualTypeDescription>,
    allocator: *const rcutils_allocator_t,
    hash_map: *mut *mut rcutils_hash_map_t,
) -> rcutils_ret_t {
    check_arg!(referenced_types, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(allocator, RCUTILS_RET_INVALID_ARGUMENT);
    check_allocator!(allocator, c"allocator is invalid", RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(hash_map, RCUTILS_RET_INVALID_ARGUMENT);
    if !(*hash_map).is_null() {
        set_error!(c"'hash_map' output argument is not pointing to null");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    match referenced_type_map(referenced_types, &*allocator) {
        Ok(map) => *hash_map = map.into_raw(),
        Err(ret) => return ret,
    }
    RCUTILS_RET_OK
}

/// `description` のフィールドが直接・間接に使う型を `seen` に集める。
unsafe fn collect_necessary(
    description: *const IndividualTypeDescription,
    referenced: *const rcutils_hash_map_t,
    seen: *mut rcutils_hash_map_t,
) -> rcutils_ret_t {
    for i in 0..(*description).fields.size {
        let field = (*description).fields.data.add(i);
        if element_type_id(field) != NESTED_TYPE {
            continue;
        }
        let name = &raw const (*field).r#type.nested_type_name;
        if (*name).data.is_null() {
            set_error!(c"Missing referenced type name");
            return RCUTILS_RET_INVALID_ARGUMENT;
        }
        if rcutils_hash_map_key_exists(seen, (&raw const (*name).data).cast()) {
            continue;
        }

        let mut necessary = null_mut::<IndividualTypeDescription>();
        let ret = map_get(referenced, name, &raw mut necessary);
        if ret == RCUTILS_RET_NOT_FOUND {
            set_error_fmt!(c"Missing referenced type: %s", (*name).data);
            return ret;
        }
        if (*name).size == 0 {
            set_error!(c"Missing referenced type name");
            return RCUTILS_RET_INVALID_ARGUMENT;
        }
        if ret != RCUTILS_RET_OK {
            set_error_fmt!(c"Could not get necessary referenced type: %s", (*name).data);
            return ret;
        }
        let type_name = (*necessary).type_name.data;
        if libc::strcmp((*name).data, type_name) != 0 {
            set_error_fmt!(
                c"Necessary referenced type name (%s) did not match field's nested type name (%s)",
                type_name,
                (*name).data
            );
            return RCUTILS_RET_INVALID_ARGUMENT;
        }

        let ret = map_set(seen, name, necessary);
        if ret != RCUTILS_RET_OK {
            set_error_fmt!(c"Failed to set hash map for key: %s", (*name).data);
            return ret;
        }
        let ret = collect_necessary(necessary, referenced, seen);
        if ret != RCUTILS_RET_OK {
            set_error_fmt!(c"Recursion failed on: %s", type_name);
            return ret;
        }
    }
    RCUTILS_RET_OK
}

unsafe fn necessary_type_map(
    main_type: *const IndividualTypeDescription,
    referenced: *const rcutils_hash_map_t,
    allocator: &rcutils_allocator_t,
) -> Result<NameMap<IndividualTypeDescription>, rcutils_ret_t> {
    let mut count = 0;
    if rcutils_hash_map_get_size(referenced, &raw mut count) != RCUTILS_RET_OK {
        set_error!(c"Could not get size of referenced types hash map");
        return Err(RCUTILS_RET_ERROR);
    }
    let map = match NameMap::new(count, allocator) {
        Ok(map) => map,
        Err(error) => {
            set_error!(match error {
                NewMapError::Allocate => c"Could not allocate hash map",
                NewMapError::Init(_) => c"Could not init hash map",
            });
            return Err(RCUTILS_RET_BAD_ALLOC);
        }
    };
    match collect_necessary(main_type, referenced, map.map) {
        RCUTILS_RET_OK => Ok(map),
        ret => Err(ret),
    }
}

/// `*seen_map` がnullなら新しい表を作り、そうでなければ渡された表に足す。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_get_necessary_referenced_type_descriptions_map(
    main_type_description: *const IndividualTypeDescription,
    referenced_types_map: *const rcutils_hash_map_t,
    allocator: *const rcutils_allocator_t,
    seen_map: *mut *mut rcutils_hash_map_t,
) -> rcutils_ret_t {
    check_arg!(main_type_description, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(referenced_types_map, RCUTILS_RET_INVALID_ARGUMENT);
    check_null_msg!(
        (*referenced_types_map).r#impl,
        c"map is not initialized",
        RCUTILS_RET_NOT_INITIALIZED
    );
    check_arg!(allocator, RCUTILS_RET_INVALID_ARGUMENT);
    check_allocator!(allocator, c"allocator is invalid", RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(seen_map, RCUTILS_RET_INVALID_ARGUMENT);
    if !(*seen_map).is_null() {
        return collect_necessary(main_type_description, referenced_types_map, *seen_map);
    }
    match necessary_type_map(main_type_description, referenced_types_map, &*allocator) {
        Ok(map) => *seen_map = map.into_raw(),
        Err(ret) => return ret,
    }
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_copy_init_sequence_from_referenced_type_descriptions_map(
    hash_map: *const rcutils_hash_map_t,
    sequence: *mut *mut Sequence<IndividualTypeDescription>,
    sort: bool,
) -> rcutils_ret_t {
    check_arg!(hash_map, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(sequence, RCUTILS_RET_INVALID_ARGUMENT);
    if !(*sequence).is_null() {
        set_error!(c"'sequence' output argument is not pointing to null");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    let mut count = 0;
    if rcutils_hash_map_get_size(hash_map, &raw mut count) != RCUTILS_RET_OK {
        set_error!(c"Could not get size of hash map");
        return RCUTILS_RET_ERROR;
    }
    let copies = allocate_zeroed::<Sequence<IndividualTypeDescription>>();
    if copies.is_null() || !sequence_reserve(copies, count) {
        destroy(copies);
        set_error!(c"Could allocate sequence");
        return RCUTILS_RET_BAD_ALLOC;
    }
    // 途中で失敗したら、作りかけは解放して `*sequence` はnullのままにする。
    for (key, description) in Entries::<IndividualTypeDescription>::new(hash_map) {
        let type_name = (*description).type_name.data;
        if libc::strcmp(key, type_name) != 0 {
            set_error_fmt!(
                c"Necessary referenced type name (%s) did not match key (%s)",
                type_name,
                key
            );
            destroy(copies);
            return RCUTILS_RET_INVALID_ARGUMENT;
        }
        if !Element::copy(description, (*copies).data.add((*copies).size)) {
            set_error_fmt!(c"Could not copy type %s to sequence", key);
            destroy(copies);
            return RCUTILS_RET_BAD_ALLOC;
        }
        (*copies).size += 1;
    }
    if sort {
        let ret = sort_by_name(copies);
        if ret != RCUTILS_RET_OK {
            set_error!(c"Could not sort copy of referenced type descriptions for validation");
            destroy(copies);
            return ret;
        }
    }
    *sequence = copies;
    RCUTILS_RET_OK
}

/// nullは後ろに並ぶ。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_referenced_type_description_sequence_sort_compare(
    lhs: *const c_void,
    rhs: *const c_void,
) -> c_int {
    match (lhs.is_null(), rhs.is_null()) {
        (true, true) => 0,
        (true, false) => 1,
        (false, true) => -1,
        (false, false) => {
            let [left, right] = [lhs, rhs].map(|item| item.cast::<IndividualTypeDescription>());
            libc::strcmp((*left).type_name.data, (*right).type_name.data)
        }
    }
}

unsafe fn sort_by_name(sequence: *mut Sequence<IndividualTypeDescription>) -> rcutils_ret_t {
    rcutils_qsort(
        (*sequence).data.cast(),
        (*sequence).size,
        size_of::<IndividualTypeDescription>(),
        Some(rosidl_runtime_c_type_description_utils_referenced_type_description_sequence_sort_compare),
    )
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_sort_referenced_type_descriptions_in_place(
    sequence: *mut Sequence<IndividualTypeDescription>,
) -> rcutils_ret_t {
    check_arg!(sequence, RCUTILS_RET_INVALID_ARGUMENT);
    sort_by_name(sequence)
}

/// `main_type_description` から使われない型を取り除く。取り除くものが無ければ並びも変えない。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_prune_referenced_type_descriptions_in_place(
    main_type_description: *const IndividualTypeDescription,
    referenced_types: *mut Sequence<IndividualTypeDescription>,
) -> rcutils_ret_t {
    check_arg!(main_type_description, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(referenced_types, RCUTILS_RET_INVALID_ARGUMENT);
    let allocator = default_allocator();
    let referenced = match referenced_type_map(referenced_types, &allocator) {
        Ok(map) => map,
        Err(ret) => {
            wrap_error!(c"Could not construct referenced type description map:\n%s");
            return ret;
        }
    };
    let necessary = match necessary_type_map(main_type_description, referenced.map, &allocator) {
        Ok(map) => map,
        Err(ret) => {
            wrap_error!(c"Could not construct necessary referenced type description map:\n%s");
            return ret;
        }
    };
    let count = necessary.len();
    if count == (*referenced_types).size {
        return RCUTILS_RET_OK;
    }

    // 表のキーと値は `referenced_types` の要素の中を指している。要素を上書きしながら表をたどると
    // 読む前のものを壊すので、必要な要素は新しい領域へ移し、残ったものを後でまとめて解放する。
    let mut kept = Sequence::<IndividualTypeDescription>::EMPTY;
    if !sequence_reserve(&raw mut kept, count) {
        set_error!(c"Could not allocate the necessary referenced type descriptions sequence");
        return RCUTILS_RET_BAD_ALLOC;
    }
    for (_, description) in Entries::<IndividualTypeDescription>::new(necessary.map) {
        core::ptr::swap(kept.data.add(kept.size), description);
        kept.size += 1;
    }
    core::ptr::swap(&raw mut kept, referenced_types);
    Element::fini(&raw mut kept);
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_field_is_valid(
    field: *const Field,
) -> rcutils_ret_t {
    check_arg!(field, RCUTILS_RET_INVALID_ARGUMENT);
    let name = (*field).name;
    if name.size == 0 {
        set_error!(c"Field is invalid: Empty name");
        return RCUTILS_RET_NOT_INITIALIZED;
    }
    if element_type_id(field) == NOT_SET {
        set_error_fmt!(c"Field `%s` is invalid: Unset type ID", name.data);
        return RCUTILS_RET_NOT_INITIALIZED;
    }
    if element_type_id(field) == NESTED_TYPE && (*field).r#type.nested_type_name.size == 0 {
        set_error_fmt!(
            c"Field `%s` is invalid: Field is nested but with empty nested type name",
            name.data
        );
        return RCUTILS_RET_NOT_INITIALIZED;
    }
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_individual_type_description_is_valid(
    description: *const IndividualTypeDescription,
) -> rcutils_ret_t {
    check_arg!(description, RCUTILS_RET_INVALID_ARGUMENT);
    let IndividualTypeDescription { type_name, fields } = *description;
    if type_name.size == 0 {
        set_error!(c"Individual type description is invalid: Empty name");
        return RCUTILS_RET_NOT_INITIALIZED;
    }
    for i in 0..fields.size {
        let ret = rosidl_runtime_c_type_description_utils_field_is_valid(fields.data.add(i));
        if ret != RCUTILS_RET_OK {
            wrap_error!(
                c"Individual type description `%s` is invalid: Invalid field:\n%s",
                type_name.data
            );
            return ret;
        }
    }
    let map = match field_map(description, &default_allocator()) {
        Ok(map) => map,
        Err(ret) => {
            wrap_error!(c"Could not construct field map for validation:\n%s");
            return ret;
        }
    };
    if fields.size != map.len() {
        set_error_fmt!(
            c"Individual type description `%s` is invalid: Duplicate fields",
            type_name.data
        );
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_type_description_is_valid(
    description: *const TypeDescription,
) -> rcutils_ret_t {
    check_arg!(description, RCUTILS_RET_INVALID_ARGUMENT);
    let main_type = &raw const (*description).type_description;
    let main_name = (*main_type).type_name;
    let ret =
        rosidl_runtime_c_type_description_utils_individual_type_description_is_valid(main_type);
    if ret != RCUTILS_RET_OK {
        if main_name.size != 0 {
            wrap_error!(
                c"Type description `%s` is invalid: Main type description is invalid:\n%s",
                main_name.data
            );
        } else {
            wrap_error!(c"Type description is invalid: Main type description is invalid:\n%s");
        }
        return ret;
    }

    let allocator = default_allocator();
    let references = &raw const (*description).referenced_type_descriptions;
    let referenced = match referenced_type_map(references, &allocator) {
        Ok(map) => map,
        Err(ret) => {
            wrap_error!(c"Could not construct referenced type description map:\n%s");
            return ret;
        }
    };
    if (*references).size != referenced.len() {
        set_error_fmt!(
            c"Type description `%s` is invalid: Duplicate referenced type descriptions",
            main_name.data
        );
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    let necessary = match necessary_type_map(main_type, referenced.map, &allocator) {
        Ok(map) => map,
        Err(ret) => {
            wrap_error!(c"Could not construct necessary referenced type description map:\n%s");
            return ret;
        }
    };
    if (*references).size != necessary.len() {
        set_error_fmt!(
            c"Type description `%s` is invalid: Unnecessary referenced type descriptions",
            main_name.data
        );
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    for i in 0..(*references).size {
        let ret = rosidl_runtime_c_type_description_utils_individual_type_description_is_valid(
            (*references).data.add(i),
        );
        if ret != RCUTILS_RET_OK {
            wrap_error!(
                c"Type description `%s` is invalid: Invalid referenced type description:\n%s",
                main_name.data
            );
            return ret;
        }
    }

    let mut sorted = Sequence::<IndividualTypeDescription>::EMPTY;
    let ret = check_sorted(references, &raw mut sorted, main_name.data);
    Element::fini(&raw mut sorted);
    ret
}

/// 複製を `sorted` に作って並べ替え、元と比べる。`sorted` の解放は呼び出し側が行う。
unsafe fn check_sorted(
    references: *const Sequence<IndividualTypeDescription>,
    sorted: *mut Sequence<IndividualTypeDescription>,
    main_name: *const c_char,
) -> rcutils_ret_t {
    if !Element::copy(references, sorted) {
        wrap_error!(c"Could not copy referenced type descriptions for validation:\n%s");
        return RCUTILS_RET_BAD_ALLOC;
    }
    let ret = sort_by_name(sorted);
    if ret != RCUTILS_RET_OK {
        wrap_error!(c"Could not sort copy of referenced type descriptions for validation:\n%s");
        return ret;
    }
    if !Element::are_equal(references, sorted) {
        wrap_error!(
            c"Type description `%s` is invalid: Referenced type descriptions not sorted:\n%s",
            main_name
        );
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_coerce_to_valid_type_description_in_place(
    type_description: *mut TypeDescription,
) -> rcutils_ret_t {
    // `type_description` は先頭のメンバーなので、nullはそのまま下の関数がエラーにする。
    let main_type = type_description.cast::<IndividualTypeDescription>();
    let ret =
        rosidl_runtime_c_type_description_utils_individual_type_description_is_valid(main_type);
    if ret != RCUTILS_RET_OK {
        wrap_error!(c"Could not make type description valid: Invalid main type description:\n%s");
        return ret;
    }
    let references = &raw mut (*type_description).referenced_type_descriptions;
    let ret = rosidl_runtime_c_type_description_utils_prune_referenced_type_descriptions_in_place(
        main_type, references,
    );
    if ret != RCUTILS_RET_OK {
        wrap_error!(
            c"Could not make type description valid: Could not prune referenced_type_descriptions:\n%s"
        );
        return ret;
    }
    let ret = sort_by_name(references);
    if ret != RCUTILS_RET_OK {
        wrap_error!(
            c"Could not make type description valid: Could not sort referenced_type_descriptions:\n%s"
        );
    }
    ret
}

/// 作りかけの `this`（nullでもよい）を捨ててエラー文を設定する。
unsafe fn abandon<T: Element>(this: *mut T, message: &CStr) -> rcutils_ret_t {
    destroy(this);
    set_error!(message);
    RCUTILS_RET_BAD_ALLOC
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_create_field(
    name: *const c_char,
    name_length: usize,
    type_id: u8,
    capacity: u64,
    string_capacity: u64,
    nested_type_name: *const c_char,
    nested_type_name_length: usize,
    default_value: *const c_char,
    default_value_length: usize,
    field: *mut *mut Field,
) -> rcutils_ret_t {
    check_arg!(name, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(nested_type_name, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(default_value, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(field, RCUTILS_RET_INVALID_ARGUMENT);
    if !(*field).is_null() {
        set_error!(c"'field' output argument is not pointing to null");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    // 全ての文字列を直後に代入するので、空文字列での初期化は省く。
    let this = allocate_zeroed::<Field>();
    if this.is_null() {
        return abandon(this, c"Could not create field");
    }
    if !assignn(&raw mut (*this).name, name, name_length) {
        return abandon(this, c"Could not assign field name");
    }
    if !assignn(&raw mut (*this).default_value, default_value, default_value_length) {
        return abandon(this, c"Could not assign field default value");
    }
    let r#type = &raw mut (*this).r#type;
    (*r#type).type_id = type_id;
    (*r#type).capacity = capacity;
    (*r#type).string_capacity = string_capacity;
    if !assignn(&raw mut (*r#type).nested_type_name, nested_type_name, nested_type_name_length) {
        return abandon(this, c"Could not assign field nested type name");
    }
    *field = this;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_create_individual_type_description(
    type_name: *const c_char,
    type_name_length: usize,
    individual_description: *mut *mut IndividualTypeDescription,
) -> rcutils_ret_t {
    check_arg!(type_name, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(individual_description, RCUTILS_RET_INVALID_ARGUMENT);
    if !(*individual_description).is_null() {
        set_error!(c"'individual_description' output argument is not pointing to null");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    let this = allocate_zeroed::<IndividualTypeDescription>();
    if this.is_null() {
        return abandon(this, c"Could not create individual description");
    }
    if !assignn(&raw mut (*this).type_name, type_name, type_name_length) {
        return abandon(this, c"Could not assign individual description type name");
    }
    *individual_description = this;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_create_type_description(
    type_name: *const c_char,
    type_name_length: usize,
    type_description: *mut *mut TypeDescription,
) -> rcutils_ret_t {
    check_arg!(type_name, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(type_description, RCUTILS_RET_INVALID_ARGUMENT);
    if !(*type_description).is_null() {
        set_error!(c"'type_description' output argument is not pointing to null");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    let this = allocate_zeroed::<TypeDescription>();
    if this.is_null() {
        return abandon(this, c"Could not create type description");
    }
    if !assignn(&raw mut (*this).type_description.type_name, type_name, type_name_length) {
        return abandon(this, c"Could not assign main individual description type name");
    }
    *type_description = this;
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_append_field(
    individual_type_description: *mut IndividualTypeDescription,
    field: *mut Field,
) -> rcutils_ret_t {
    check_arg!(individual_type_description, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(field, RCUTILS_RET_INVALID_ARGUMENT);
    let fields = &raw mut (*individual_type_description).fields;
    match sequence_append(fields, [field.cast_const()].into_iter()) {
        Ok(()) => RCUTILS_RET_OK,
        Err(AppendError::Allocate) => {
            set_error!(c"Could not realloc individual type description fields sequence");
            RCUTILS_RET_BAD_ALLOC
        }
        Err(AppendError::Copy(_)) => {
            set_error!(c"Could not copy into new individual type description field element");
            RCUTILS_RET_ERROR
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_append_referenced_individual_type_description(
    type_description: *mut TypeDescription,
    referenced_type_description: *mut IndividualTypeDescription,
    sort: bool,
) -> rcutils_ret_t {
    check_arg!(type_description, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(referenced_type_description, RCUTILS_RET_INVALID_ARGUMENT);
    let references = &raw mut (*type_description).referenced_type_descriptions;
    match sequence_append(references, [referenced_type_description.cast_const()].into_iter()) {
        Ok(()) => {}
        Err(AppendError::Allocate) => {
            set_error!(c"Could not realloc type description referenced type descriptions sequence");
            return RCUTILS_RET_BAD_ALLOC;
        }
        Err(AppendError::Copy(_)) => {
            set_error!(
                c"Could not copy into new type description referenced type descriptions element"
            );
            return RCUTILS_RET_ERROR;
        }
    }
    if sort {
        let ret = sort_by_name(references);
        if ret != RCUTILS_RET_OK {
            set_error!(c"Could not sort copy of referenced type descriptions for validation");
            return ret;
        }
    }
    RCUTILS_RET_OK
}

/// 追加する型そのものと、それが参照する型を全て足す。
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_append_referenced_type_description(
    type_description: *mut TypeDescription,
    type_description_to_append: *mut TypeDescription,
    coerce_to_valid: bool,
) -> rcutils_ret_t {
    check_arg!(type_description, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(type_description_to_append, RCUTILS_RET_INVALID_ARGUMENT);
    let references = &raw mut (*type_description).referenced_type_descriptions;
    let main_type = &raw const (*type_description_to_append).type_description;
    let appended = (*type_description_to_append).referenced_type_descriptions;
    let sources = (0..appended.size.saturating_add(1))
        .map(|i| if i == 0 { main_type } else { appended.data.add(i - 1).cast_const() });
    match sequence_append(references, sources) {
        Ok(()) => {}
        Err(AppendError::Allocate) => {
            set_error!(c"Could not realloc type description referenced type descriptions sequence");
            return RCUTILS_RET_BAD_ALLOC;
        }
        Err(AppendError::Copy(0)) => {
            set_error!(
                c"Could not copy into new type description referenced type descriptions element"
            );
            return RCUTILS_RET_ERROR;
        }
        Err(AppendError::Copy(_)) => {
            set_error!(c"Could not copy new type description referenced type descriptions element");
            return RCUTILS_RET_BAD_ALLOC;
        }
    }
    if coerce_to_valid
        && rosidl_runtime_c_type_description_utils_coerce_to_valid_type_description_in_place(
            type_description,
        ) != RCUTILS_RET_OK
    {
        wrap_error!(c"Could not coerce type description to valid:\n%s");
        return RCUTILS_RET_WARN;
    }
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_get_referenced_type_description_as_type_description(
    referenced_descriptions: *const Sequence<IndividualTypeDescription>,
    referenced_description: *const IndividualTypeDescription,
    output_description: *mut *mut TypeDescription,
    coerce_to_valid: bool,
) -> rcutils_ret_t {
    check_arg!(referenced_descriptions, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(referenced_description, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(output_description, RCUTILS_RET_INVALID_ARGUMENT);
    if !(*output_description).is_null() {
        set_error!(c"'output_description' output argument is not pointing to null");
        return RCUTILS_RET_INVALID_ARGUMENT;
    }
    let this = allocate_zeroed::<TypeDescription>();
    if this.is_null() {
        return abandon(this, c"Could not create output type description");
    }
    if !Element::copy(referenced_description, &raw mut (*this).type_description) {
        abandon(this, c"Could not copy referenced type description into main description");
        return RCUTILS_RET_ERROR;
    }
    if !Element::copy(referenced_descriptions, &raw mut (*this).referenced_type_descriptions) {
        abandon(this, c"Could not copy referenced type descriptions");
        return RCUTILS_RET_ERROR;
    }
    if coerce_to_valid {
        let ret =
            rosidl_runtime_c_type_description_utils_coerce_to_valid_type_description_in_place(this);
        if ret != RCUTILS_RET_OK {
            abandon(this, c"Could not coerce output type description to valid");
            return ret;
        }
    }
    *output_description = this;
    RCUTILS_RET_OK
}

/// 文字列に含まれる `from` を全て `to` に置き換える。
unsafe fn replace_in(
    string: *mut rosidl_runtime_c__String,
    from: *const c_char,
    to: *const c_char,
) -> bool {
    let allocator = default_allocator();
    let replaced = rcutils_repl_str((*string).data, from, to, &raw const allocator);
    if replaced.is_null() {
        return false;
    }
    // 同じアロケータの領域なので、写さずにそのまま持たせる。
    allocator.free((*string).data.cast());
    let size = libc::strlen(replaced);
    string.write(rosidl_runtime_c__String { data: replaced, size, capacity: size + 1 });
    true
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_repl_individual_type_description_type_names_in_place(
    individual_type_description: *mut IndividualTypeDescription,
    from: *const c_char,
    to: *const c_char,
) -> rcutils_ret_t {
    check_arg!(individual_type_description, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(from, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(to, RCUTILS_RET_INVALID_ARGUMENT);
    if !replace_in(&raw mut (*individual_type_description).type_name, from, to) {
        set_error!(c"Could not replace individual type description type name");
        return RCUTILS_RET_ERROR;
    }
    let Sequence { data, size, .. } = (*individual_type_description).fields;
    let count = if data.is_null() { 0 } else { size };
    for i in 0..count {
        let name = &raw mut (*data.add(i)).r#type.nested_type_name;
        if (*name).size != 0 && !replace_in(name, from, to) {
            set_error!(
                c"Could not replace individual type description field nested type name. Beware: Partial in-place replacements might have already happened."
            );
            return RCUTILS_RET_ERROR;
        }
    }
    RCUTILS_RET_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rosidl_runtime_c_type_description_utils_repl_all_type_description_type_names_in_place(
    type_description: *mut TypeDescription,
    from: *const c_char,
    to: *const c_char,
) -> rcutils_ret_t {
    check_arg!(type_description, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(from, RCUTILS_RET_INVALID_ARGUMENT);
    check_arg!(to, RCUTILS_RET_INVALID_ARGUMENT);
    let ret =
        rosidl_runtime_c_type_description_utils_repl_individual_type_description_type_names_in_place(
            &raw mut (*type_description).type_description,
            from,
            to,
        );
    if ret != RCUTILS_RET_OK {
        wrap_error!(c"Could not replace main type description type name:\n%s");
        return ret;
    }
    let Sequence { data, size, .. } = (*type_description).referenced_type_descriptions;
    let count = if data.is_null() { 0 } else { size };
    for i in 0..count {
        let ret = rosidl_runtime_c_type_description_utils_repl_individual_type_description_type_names_in_place(
            data.add(i),
            from,
            to,
        );
        if ret != RCUTILS_RET_OK {
            wrap_error!(
                c"Could not replace type names in referenced type. Beware: Partial in-place replacements might have already happened:\n%s"
            );
            return ret;
        }
    }
    RCUTILS_RET_OK
}
