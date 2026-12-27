//! `rcl_action/graph.h`
use core::ffi::{CStr, c_char};
use ros2_abi::libc;
use ros2_abi::rcl::*;
use ros2_abi::rcutils::*;
use ros2_abi::{check_arg, set_error, write_stderr};

/// アクションは、名前がこれで終わり、型が `TYPE_SUFFIX` で終わるトピックを持つ。
const NAME_SUFFIX: &CStr = c"/_action/feedback";
const TYPE_SUFFIX: &CStr = c"_FeedbackMessage";

/// `name` が `suffix` で終わるとき、その手前までの長さ。
///
/// 上流に合わせて、`suffix` が途中にも現れる名前は対象にしない。
unsafe fn stem_length(name: *const c_char, suffix: &CStr) -> Option<usize> {
    let found = libc::strstr(name, suffix.as_ptr());
    if found.is_null() || *found.add(suffix.count_bytes()) != 0 {
        return None;
    }
    Some(found.offset_from(name) as usize)
}

unsafe fn filter_action_names(
    topics: &rcl_names_and_types_t,
    allocator: *mut rcl_allocator_t,
    actions: *mut rcl_names_and_types_t,
) -> rcl_ret_t {
    let names = topics.names.data;
    let is_action = |index: &usize| unsafe {
        // SAFETY: `index` は `names` の個数より小さい。
        stem_length(*names.add(*index), NAME_SUFFIX).is_some()
    };
    let count = (0..topics.names.size).filter(is_action).count();
    if count == 0 {
        return RCL_RET_OK;
    }
    let ret = rcl_names_and_types_init(actions, count, allocator);
    if ret != RCL_RET_OK {
        return ret;
    }
    let mut ret = RCL_RET_OK;
    for (output, input) in (0..topics.names.size).filter(is_action).enumerate() {
        ret = copy_action(topics, input, allocator, actions, output);
        if ret != RCL_RET_OK {
            if rcl_names_and_types_fini(actions) != RCL_RET_OK {
                write_stderr!(c"Freeing names and types failed while handling a previous error. Leaking memory!\n");
            }
            break;
        }
    }
    ret
}

/// `topics` の `input` 番目を、アクションの名前と型に直して `actions` の `output` 番目に入れる。
unsafe fn copy_action(
    topics: &rcl_names_and_types_t,
    input: usize,
    allocator: *mut rcl_allocator_t,
    actions: *mut rcl_names_and_types_t,
    output: usize,
) -> rcl_ret_t {
    let copy_stem = |source: *const c_char, suffix| unsafe {
        // SAFETY: `source` は `topics` が持つNUL終端の文字列。
        let length = stem_length(source, suffix).unwrap_or_else(|| libc::strlen(source));
        rcutils_strndup(source, length, *allocator)
    };
    let name = copy_stem(*topics.names.data.add(input), NAME_SUFFIX);
    if name.is_null() {
        set_error!(c"Failed to allocate memory for action name");
        return RCL_RET_BAD_ALLOC;
    }
    *(*actions).names.data.add(output) = name;

    let topic_types = &*topics.types.add(input);
    let action_types = (*actions).types.add(output);
    if rcutils_string_array_init(action_types, topic_types.size, allocator) != RCUTILS_RET_OK {
        forward_error!();
        return RCL_RET_BAD_ALLOC;
    }
    for index in 0..topic_types.size {
        let type_name = copy_stem(*topic_types.data.add(index), TYPE_SUFFIX);
        if type_name.is_null() {
            set_error!(c"Failed to allocate memory for action type");
            return RCL_RET_BAD_ALLOC;
        }
        *(*action_types).data.add(index) = type_name;
    }
    RCL_RET_OK
}

/// `topics` からアクションだけを `actions` に取り出し、`topics` を解放する。
unsafe fn take_actions(
    mut topics: rcl_names_and_types_t,
    allocator: *mut rcl_allocator_t,
    actions: *mut rcl_names_and_types_t,
    report_leak: unsafe fn(),
) -> rcl_ret_t {
    let ret = filter_action_names(&topics, allocator, actions);
    let fini_ret = rcl_names_and_types_fini(&mut topics);
    if fini_ret != RCL_RET_OK {
        if rcl_names_and_types_fini(actions) != RCL_RET_OK {
            report_leak();
        }
        return fini_ret;
    }
    ret
}

const LEAK: &CStr =
    c"Freeing names and types failed while handling a previous error. Leaking memory!\n";

macro_rules! names_and_types_by_node {
    ($function:ident, $query:ident) => {
        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $function(
            node: *const rcl_node_t,
            allocator: *mut rcl_allocator_t,
            node_name: *const c_char,
            node_namespace: *const c_char,
            action_names_and_types: *mut rcl_names_and_types_t,
        ) -> rcl_ret_t {
            check_arg!(action_names_and_types, RCL_RET_INVALID_ARGUMENT);
            let mut topics = rcl_names_and_types_t::ZERO;
            let ret = $query(node, allocator, false, node_name, node_namespace, &mut topics);
            if ret != RCL_RET_OK {
                return ret;
            }
            take_actions(topics, allocator, action_names_and_types, || write_stderr!(LEAK))
        }
    };
}

names_and_types_by_node!(
    rcl_action_get_client_names_and_types_by_node,
    rcl_get_subscriber_names_and_types_by_node
);
names_and_types_by_node!(
    rcl_action_get_server_names_and_types_by_node,
    rcl_get_publisher_names_and_types_by_node
);

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_get_names_and_types(
    node: *const rcl_node_t,
    allocator: *mut rcl_allocator_t,
    action_names_and_types: *mut rcl_names_and_types_t,
) -> rcl_ret_t {
    check_arg!(action_names_and_types, RCL_RET_INVALID_ARGUMENT);
    let mut topics = rcl_names_and_types_t::ZERO;
    let ret = rcl_get_topic_names_and_types(node, allocator, false, &mut topics);
    if ret != RCL_RET_OK {
        return ret;
    }
    take_actions(topics, allocator, action_names_and_types, || set_error!(LEAK))
}

type QueryByNode = unsafe extern "C-unwind" fn(
    *const rcl_node_t,
    *mut rcl_allocator_t,
    *const c_char,
    *const c_char,
    *mut rcl_names_and_types_t,
) -> rcl_ret_t;

/// `query` が返すアクションのうち `action_name` に一致するものを、全ノードで数える。
unsafe fn count_entities(
    node: *const rcl_node_t,
    action_name: *const c_char,
    count: *mut usize,
    query: QueryByNode,
) -> rcl_ret_t {
    if !rcl_node_is_valid(node) {
        return RCL_RET_NODE_INVALID;
    }
    check_arg!(action_name, RCL_RET_INVALID_ARGUMENT);
    if *action_name == 0 {
        set_error!(c"action_name must not be empty");
        return RCL_RET_INVALID_ARGUMENT;
    }
    check_arg!(count, RCL_RET_INVALID_ARGUMENT);
    *count = 0;

    let mut allocator = rcutils_get_default_allocator();
    let mut names = rcutils_string_array_t::ZERO;
    let mut namespaces = rcutils_string_array_t::ZERO;
    let mut ret = rcl_get_node_names(node, allocator, &mut names, &mut namespaces);
    if ret != RCL_RET_OK {
        return ret;
    }
    for index in 0..names.size {
        let name = *names.data.add(index);
        let namespace = *namespaces.data.add(index);
        let mut actions = rcl_names_and_types_t::ZERO;
        ret = query(node, &mut allocator, name, namespace, &mut actions);
        if ret == RCL_RET_NODE_NAME_NON_EXISTENT {
            // 一覧を取ってからここまでの間に消えたノード
            rcutils_reset_error();
            ret = RCL_RET_OK;
            continue;
        }
        if ret != RCL_RET_OK {
            break;
        }
        for action in 0..actions.names.size {
            if libc::strcmp(*actions.names.data.add(action), action_name) == 0 {
                *count += 1;
            }
        }
        if rcl_names_and_types_fini(&mut actions) != RCL_RET_OK {
            write_stderr!(
                c"Freeing action names and types failed while counting. Leaking memory!\n"
            );
        }
    }
    for array in [&mut names, &mut namespaces] {
        if rcutils_string_array_fini(array) != RCUTILS_RET_OK && ret == RCL_RET_OK {
            forward_error!();
            ret = RCL_RET_ERROR;
        }
    }
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_count_clients(
    node: *const rcl_node_t,
    action_name: *const c_char,
    count: *mut usize,
) -> rcl_ret_t {
    count_entities(node, action_name, count, rcl_action_get_client_names_and_types_by_node)
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_action_count_servers(
    node: *const rcl_node_t,
    action_name: *const c_char,
    count: *mut usize,
) -> rcl_ret_t {
    count_entities(node, action_name, count, rcl_action_get_server_names_and_types_by_node)
}
