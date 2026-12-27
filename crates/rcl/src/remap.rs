//! 名前の付け替え（`rcl/remap.h`、`src/rcl/remap_impl.h`）
use core::ffi::{c_char, c_int};
use core::ptr::{null, null_mut};
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::{
    can_set_msg_and_return_with, check_allocator, check_arg, check_null_msg, set_error,
};

hidden!(rcl_remap_name);

#[unsafe(no_mangle)]
pub extern "C-unwind" fn rcl_get_zero_initialized_remap() -> rcl_remap_t {
    rcl_remap_t { r#impl: null_mut() }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_remap_copy(
    rule: *const rcl_remap_t,
    rule_out: *mut rcl_remap_t,
) -> rcl_ret_t {
    can_set_msg_and_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_set_msg_and_return_with!(RCL_RET_BAD_ALLOC);
    check_arg!(rule, RCL_RET_INVALID_ARGUMENT);
    check_arg!(rule_out, RCL_RET_INVALID_ARGUMENT);
    check_null_msg!((*rule).r#impl, c"rule->impl argument is null", RCL_RET_INVALID_ARGUMENT);
    if !(*rule_out).r#impl.is_null() {
        set_error!(c"rule_out must be zero initialized");
        return RCL_RET_INVALID_ARGUMENT;
    }

    let source = *(*rule).r#impl;
    let allocator = source.allocator;
    let copy = allocator.alloc(size_of::<rcl_remap_impl_t>()).cast::<rcl_remap_impl_t>();
    if copy.is_null() {
        return RCL_RET_BAD_ALLOC;
    }
    // 途中で失敗しても `rcl_remap_fini` に渡せるように、先に全体を埋める。
    copy.write(rcl_remap_impl_t {
        node_name: null_mut(),
        r#match: null_mut(),
        replacement: null_mut(),
        ..source
    });
    (*rule_out).r#impl = copy;
    for (from, to) in [
        (source.node_name, &raw mut (*copy).node_name),
        (source.r#match, &raw mut (*copy).r#match),
        (source.replacement, &raw mut (*copy).replacement),
    ] {
        if from.is_null() {
            continue;
        }
        *to = rcutils_strdup(from, allocator);
        if (*to).is_null() {
            if rcl_remap_fini(rule_out) != RCL_RET_OK {
                set_error!(c"Error while finalizing remap rule due to another error");
            }
            return RCL_RET_BAD_ALLOC;
        }
    }
    RCL_RET_OK
}

/// どの規則を探すか。
struct Query {
    type_bitmask: rcl_remap_type_t,
    /// トピック・サービスの規則だけが使う。
    name: *const c_char,
    node_name: *const c_char,
    node_namespace: *const c_char,
    substitutions: *const rcutils_string_map_t,
    allocator: rcl_allocator_t,
}

const NAME_REMAP: rcl_remap_type_t = RCL_TOPIC_REMAP | RCL_SERVICE_REMAP;

impl Query {
    /// 絶対名に展開する。
    unsafe fn expand(&self, name: *const c_char, output: *mut *mut c_char) -> rcl_ret_t {
        rcl_expand_topic_name(
            name,
            self.node_name,
            self.node_namespace,
            self.substitutions,
            self.allocator,
            output,
        )
    }

    unsafe fn matches(&self, rule: &rcl_remap_impl_t) -> Result<bool, rcl_ret_t> {
        if rule.r#type & self.type_bitmask == 0 {
            return Ok(false);
        }
        if !rule.node_name.is_null() && libc::strcmp(rule.node_name, self.node_name) != 0 {
            return Ok(false);
        }
        if rule.r#type & NAME_REMAP == 0 {
            return Ok(true);
        }
        let mut expanded = null_mut();
        match self.expand(rule.r#match, &raw mut expanded) {
            RCL_RET_OK => {}
            ret => {
                rcutils_reset_error();
                return match ret {
                    // 規則ではなく呼び出し側の問題なので、次の規則でも同じことが起きる。
                    RCL_RET_NODE_INVALID_NAMESPACE
                    | RCL_RET_NODE_INVALID_NAME
                    | RCL_RET_BAD_ALLOC => Err(ret),
                    _ => Ok(false),
                };
            }
        }
        let matched = !self.name.is_null() && libc::strcmp(expanded, self.name) == 0;
        self.allocator.free(expanded.cast());
        Ok(matched)
    }

    unsafe fn first_match(
        &self,
        rules: *const rcl_remap_t,
        count: c_int,
    ) -> Result<Option<*const rcl_remap_impl_t>, rcl_ret_t> {
        for i in 0..usize::try_from(count).unwrap_or(0) {
            let rule = (*rules.add(i)).r#impl;
            if self.matches(&*rule)? {
                return Ok(Some(rule));
            }
        }
        Ok(None)
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_remap_name(
    local_arguments: *const rcl_arguments_t,
    global_arguments: *const rcl_arguments_t,
    type_bitmask: rcl_remap_type_t,
    name: *const c_char,
    node_name: *const c_char,
    node_namespace: *const c_char,
    substitutions: *const rcutils_string_map_t,
    allocator: rcl_allocator_t,
    output_name: *mut *mut c_char,
) -> rcl_ret_t {
    check_arg!(node_name, RCL_RET_INVALID_ARGUMENT);
    check_arg!(output_name, RCL_RET_INVALID_ARGUMENT);
    // ノードに渡された引数を、プロセス全体の引数より先に見る。
    let scopes = [local_arguments, global_arguments]
        .map(|arguments| if arguments.is_null() { null_mut() } else { (*arguments).r#impl });
    if scopes.iter().all(|arguments| arguments.is_null()) {
        set_error!(c"local_arguments invalid and not using global arguments");
        return RCL_RET_INVALID_ARGUMENT;
    }
    *output_name = null_mut();

    let query = Query { type_bitmask, name, node_name, node_namespace, substitutions, allocator };
    for arguments in scopes {
        if arguments.is_null() {
            continue;
        }
        let rule = match query.first_match((*arguments).remap_rules, (*arguments).num_remap_rules) {
            Ok(Some(rule)) => rule,
            Ok(None) => continue,
            Err(ret) => return ret,
        };
        if (*rule).r#type & NAME_REMAP != 0 {
            let ret = query.expand((*rule).replacement, output_name);
            if ret != RCL_RET_OK {
                return ret;
            }
        } else {
            *output_name = rcutils_strdup((*rule).replacement, allocator);
        }
        check_null_msg!(*output_name, c"Failed to set output", RCL_RET_ERROR);
        return RCL_RET_OK;
    }
    RCL_RET_OK
}

unsafe fn remap_endpoint_name(
    arguments: [*const rcl_arguments_t; 2],
    type_bitmask: rcl_remap_type_t,
    name: *const c_char,
    node_name: *const c_char,
    node_namespace: *const c_char,
    allocator: rcl_allocator_t,
    output_name: *mut *mut c_char,
) -> rcl_ret_t {
    let mut substitutions = rcutils_get_zero_initialized_string_map();
    let mut ret = RCL_RET_ERROR;
    if rcutils_string_map_init(&raw mut substitutions, 0, allocator) == RCUTILS_RET_OK {
        ret = rcl_get_default_topic_name_substitutions(&raw mut substitutions);
        if ret == RCL_RET_OK {
            ret = rcl_remap_name(
                arguments[0],
                arguments[1],
                type_bitmask,
                name,
                node_name,
                node_namespace,
                &raw const substitutions,
                allocator,
                output_name,
            );
        }
    }
    if rcutils_string_map_fini(&raw mut substitutions) != RCUTILS_RET_OK {
        return RCL_RET_ERROR;
    }
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_remap_topic_name(
    local_arguments: *const rcl_arguments_t,
    global_arguments: *const rcl_arguments_t,
    topic_name: *const c_char,
    node_name: *const c_char,
    node_namespace: *const c_char,
    allocator: rcl_allocator_t,
    output_name: *mut *mut c_char,
) -> rcl_ret_t {
    check_allocator!(&allocator, c"allocator is invalid", RCL_RET_INVALID_ARGUMENT);
    check_arg!(topic_name, RCL_RET_INVALID_ARGUMENT);
    remap_endpoint_name(
        [local_arguments, global_arguments],
        RCL_TOPIC_REMAP,
        topic_name,
        node_name,
        node_namespace,
        allocator,
        output_name,
    )
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_remap_service_name(
    local_arguments: *const rcl_arguments_t,
    global_arguments: *const rcl_arguments_t,
    service_name: *const c_char,
    node_name: *const c_char,
    node_namespace: *const c_char,
    allocator: rcl_allocator_t,
    output_name: *mut *mut c_char,
) -> rcl_ret_t {
    check_allocator!(&allocator, c"allocator is invalid", RCL_RET_INVALID_ARGUMENT);
    check_arg!(service_name, RCL_RET_INVALID_ARGUMENT);
    remap_endpoint_name(
        [local_arguments, global_arguments],
        RCL_SERVICE_REMAP,
        service_name,
        node_name,
        node_namespace,
        allocator,
        output_name,
    )
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_remap_node_name(
    local_arguments: *const rcl_arguments_t,
    global_arguments: *const rcl_arguments_t,
    node_name: *const c_char,
    allocator: rcl_allocator_t,
    output_name: *mut *mut c_char,
) -> rcl_ret_t {
    can_set_msg_and_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_set_msg_and_return_with!(RCL_RET_NODE_INVALID_NAME);
    can_set_msg_and_return_with!(RCL_RET_BAD_ALLOC);
    can_set_msg_and_return_with!(RCL_RET_ERROR);
    check_arg!(node_name, RCL_RET_INVALID_ARGUMENT);
    check_allocator!(&allocator, c"allocator is invalid", RCL_RET_INVALID_ARGUMENT);
    rcl_remap_name(
        local_arguments,
        global_arguments,
        RCL_NODENAME_REMAP,
        null(),
        node_name,
        null(),
        null(),
        allocator,
        output_name,
    )
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_remap_node_namespace(
    local_arguments: *const rcl_arguments_t,
    global_arguments: *const rcl_arguments_t,
    node_name: *const c_char,
    allocator: rcl_allocator_t,
    output_namespace: *mut *mut c_char,
) -> rcl_ret_t {
    can_set_msg_and_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_set_msg_and_return_with!(RCL_RET_NODE_INVALID_NAMESPACE);
    can_set_msg_and_return_with!(RCL_RET_BAD_ALLOC);
    can_set_msg_and_return_with!(RCL_RET_ERROR);
    check_arg!(node_name, RCL_RET_INVALID_ARGUMENT);
    check_allocator!(&allocator, c"allocator is invalid", RCL_RET_INVALID_ARGUMENT);
    rcl_remap_name(
        local_arguments,
        global_arguments,
        RCL_NAMESPACE_REMAP,
        null(),
        node_name,
        null(),
        null(),
        allocator,
        output_namespace,
    )
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_remap_fini(rule: *mut rcl_remap_t) -> rcl_ret_t {
    check_arg!(rule, RCL_RET_INVALID_ARGUMENT);
    let remap = (*rule).r#impl;
    check_null_msg!(remap, c"rcl_remap_t finalized twice", RCL_RET_ERROR);
    let allocator = (*remap).allocator;
    for text in [(*remap).node_name, (*remap).r#match, (*remap).replacement] {
        if !text.is_null() {
            allocator.free(text.cast());
        }
    }
    allocator.free(remap.cast());
    (*rule).r#impl = null_mut();
    RCL_RET_OK
}
