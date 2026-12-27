//! `rcl/type_description_conversions.h`
//!
//! `rosidl_runtime_c` の型と `type_description_interfaces` のメッセージは、並びは同じだが確保と解放の
//! 関数が別にある。中身の写し方は共通にし、確保する関数だけを差し替える。
use core::ptr::null_mut;
use ros2_abi::check_arg;
use ros2_abi::interfaces::*;
use ros2_abi::rosidl::*;

type Description = rosidl_runtime_c__type_description__TypeDescription;
type Individual = rosidl_runtime_c__type_description__IndividualTypeDescription;
type Fields = rosidl_runtime_c__type_description__Field__Sequence;
type Sources = rosidl_runtime_c__type_description__TypeSource__Sequence;

/// `out` は初期化済み。失敗したときの片付けは、全体を持つ呼び出し側の destroy に任せる。
unsafe fn copy_individual(
    input: *const Individual,
    out: *mut Individual,
    init_fields: unsafe extern "C-unwind" fn(*mut Fields, usize) -> bool,
) -> bool {
    let count = (*input).fields.size;
    if !rosidl_runtime_c__String__copy(&raw const (*input).type_name, &raw mut (*out).type_name)
        || !init_fields(&raw mut (*out).fields, count)
    {
        return false;
    }
    for i in 0..count {
        let from = (*input).fields.data.add(i);
        let to = (*out).fields.data.add(i);
        if !rosidl_runtime_c__String__copy(&raw const (*from).name, &raw mut (*to).name)
            || !copy_unless_empty(&raw const (*from).default_value, &raw mut (*to).default_value)
            || !copy_unless_empty(
                &raw const (*from).r#type.nested_type_name,
                &raw mut (*to).r#type.nested_type_name,
            )
        {
            return false;
        }
        (*to).r#type.type_id = (*from).r#type.type_id;
        (*to).r#type.capacity = (*from).r#type.capacity;
        (*to).r#type.string_capacity = (*from).r#type.string_capacity;
    }
    true
}

/// 生成コードの静的な型記述は、空文字列の `data` が null のことがあり、そのままでは写せない。
unsafe fn copy_unless_empty(
    from: *const rosidl_runtime_c__String,
    to: *mut rosidl_runtime_c__String,
) -> bool {
    (*from).size == 0 || rosidl_runtime_c__String__copy(from, to)
}

unsafe fn copy_description(
    input: *const Description,
    out: *mut Description,
    init_referenced: unsafe extern "C-unwind" fn(
        *mut rosidl_runtime_c__type_description__IndividualTypeDescription__Sequence,
        usize,
    ) -> bool,
    init_fields: unsafe extern "C-unwind" fn(*mut Fields, usize) -> bool,
) -> bool {
    let count = (*input).referenced_type_descriptions.size;
    init_referenced(&raw mut (*out).referenced_type_descriptions, count)
        && copy_individual(
            &raw const (*input).type_description,
            &raw mut (*out).type_description,
            init_fields,
        )
        && (0..count).all(|i| {
            copy_individual(
                (*input).referenced_type_descriptions.data.add(i),
                (*out).referenced_type_descriptions.data.add(i),
                init_fields,
            )
        })
}

unsafe fn copy_sources(
    input: *const Sources,
    out: *mut Sources,
    copy_contents: unsafe fn(
        *const rosidl_runtime_c__String,
        *mut rosidl_runtime_c__String,
    ) -> bool,
) -> bool {
    (0..(*input).size).all(|i| {
        let from = (*input).data.add(i);
        let to = (*out).data.add(i);
        rosidl_runtime_c__String__copy(&raw const (*from).type_name, &raw mut (*to).type_name)
            && rosidl_runtime_c__String__copy(&raw const (*from).encoding, &raw mut (*to).encoding)
            && copy_contents(&raw const (*from).raw_file_contents, &raw mut (*to).raw_file_contents)
    })
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_convert_type_description_runtime_to_msg(
    runtime_description: *const Description,
) -> *mut type_description_interfaces__msg__TypeDescription {
    check_arg!(runtime_description, null_mut());
    let out = type_description_interfaces__msg__TypeDescription__create();
    check_arg!(out, null_mut());
    if !copy_description(
        runtime_description,
        out,
        type_description_interfaces__msg__IndividualTypeDescription__Sequence__init,
        type_description_interfaces__msg__Field__Sequence__init,
    ) {
        type_description_interfaces__msg__TypeDescription__destroy(out);
        return null_mut();
    }
    out
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_convert_type_description_msg_to_runtime(
    description_msg: *const type_description_interfaces__msg__TypeDescription,
) -> *mut Description {
    check_arg!(description_msg, null_mut());
    let out = rosidl_runtime_c__type_description__TypeDescription__create();
    check_arg!(out, null_mut());
    if !copy_description(
        description_msg,
        out,
        rosidl_runtime_c__type_description__IndividualTypeDescription__Sequence__init,
        rosidl_runtime_c__type_description__Field__Sequence__init,
    ) {
        rosidl_runtime_c__type_description__TypeDescription__destroy(out);
        return null_mut();
    }
    out
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_convert_type_source_sequence_runtime_to_msg(
    runtime_type_sources: *const Sources,
) -> *mut type_description_interfaces__msg__TypeSource__Sequence {
    check_arg!(runtime_type_sources, null_mut());
    let out = type_description_interfaces__msg__TypeSource__Sequence__create(
        (*runtime_type_sources).size,
    );
    check_arg!(out, null_mut());
    if !copy_sources(runtime_type_sources, out, copy_unless_empty) {
        type_description_interfaces__msg__TypeSource__Sequence__destroy(out);
        return null_mut();
    }
    out
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_convert_type_source_sequence_msg_to_runtime(
    type_sources_msg: *const type_description_interfaces__msg__TypeSource__Sequence,
) -> *mut Sources {
    check_arg!(type_sources_msg, null_mut());
    let out =
        rosidl_runtime_c__type_description__TypeSource__Sequence__create((*type_sources_msg).size);
    check_arg!(out, null_mut());
    let copy = |from, to| rosidl_runtime_c__String__copy(from, to);
    if !copy_sources(type_sources_msg, out, copy) {
        rosidl_runtime_c__type_description__TypeSource__Sequence__destroy(out);
        return null_mut();
    }
    out
}
