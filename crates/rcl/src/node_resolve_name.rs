//! トピック名・サービス名の解決（`rcl_node_resolve_name`）
use core::ffi::{CStr, c_char};
use core::ptr::{null, null_mut};
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::*;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{check_arg, set_error};

struct Request {
    local_args: *const rcl_arguments_t,
    global_args: *const rcl_arguments_t,
    input: *const c_char,
    node_name: *const c_char,
    node_namespace: *const c_char,
    allocator: rcl_allocator_t,
    is_service: bool,
    only_expand: bool,
}

impl Request {
    /// 展開 → リマップ → 検査。成功したら `resolved` に結果を書く。
    unsafe fn resolve(
        &self,
        substitutions: *mut rcutils_string_map_t,
        resolved: &mut *mut c_char,
    ) -> rcl_ret_t {
        match rcl_get_default_topic_name_substitutions(substitutions) {
            RCL_RET_OK => {}
            RCL_RET_BAD_ALLOC => return RCL_RET_BAD_ALLOC,
            _ => return RCL_RET_ERROR,
        }
        let ret = rcl_expand_topic_name(
            self.input,
            self.node_name,
            self.node_namespace,
            substitutions,
            self.allocator,
            resolved,
        );
        if ret != RCL_RET_OK {
            return ret;
        }
        if !self.only_expand {
            let mut remapped = null_mut();
            let ret = rcl_remap_name(
                self.local_args,
                self.global_args,
                if self.is_service { RCL_SERVICE_REMAP } else { RCL_TOPIC_REMAP },
                *resolved,
                self.node_name,
                self.node_namespace,
                substitutions,
                self.allocator,
                &raw mut remapped,
            );
            if ret != RCL_RET_OK {
                return ret;
            }
            if !remapped.is_null() {
                self.allocator.free((*resolved).cast());
                *resolved = remapped;
            }
        }

        let mut result = RMW_TOPIC_VALID;
        if rmw_validate_full_topic_name(*resolved, &raw mut result, null_mut()) != RMW_RET_OK {
            let error = rcutils_get_error_string();
            rcutils_reset_error();
            set_error!(CStr::from_ptr(error.str.as_ptr()));
            return RCL_RET_ERROR;
        }
        if result != RMW_TOPIC_VALID {
            set_error!(CStr::from_ptr(rmw_full_topic_name_validation_result_string(result)));
            return RCL_RET_TOPIC_NAME_INVALID;
        }
        RCL_RET_OK
    }
}

unsafe fn resolve_name(request: &Request, output_topic_name: *mut *mut c_char) -> rcl_ret_t {
    check_arg!(output_topic_name, RCL_RET_INVALID_ARGUMENT);
    let mut substitutions = rcutils_get_zero_initialized_string_map();
    let map_ret = rcutils_string_map_init(&raw mut substitutions, 0, request.allocator);
    if map_ret != RCUTILS_RET_OK {
        let error = rcutils_get_error_string();
        rcutils_reset_error();
        set_error!(CStr::from_ptr(error.str.as_ptr()));
        return if map_ret == RCUTILS_RET_BAD_ALLOC { RCL_RET_BAD_ALLOC } else { RCL_RET_ERROR };
    }

    let mut resolved = null_mut();
    let mut ret = request.resolve(&raw mut substitutions, &mut resolved);

    let map_ret = rcutils_string_map_fini(&raw mut substitutions);
    if map_ret != RCUTILS_RET_OK {
        let error = rcutils_get_error_string();
        rcutils_reset_error();
        if ret == RCL_RET_OK {
            set_error!(CStr::from_ptr(error.str.as_ptr()));
            ret = RCL_RET_ERROR;
        } else {
            log!(
                rcl_resolve_name,
                RCUTILS_LOG_SEVERITY_ERROR,
                c"failed to fini string_map (%d) during error handling: %s",
                map_ret,
                error.str.as_ptr()
            );
        }
    }
    if ret == RCL_RET_OK {
        *output_topic_name = resolved;
    } else {
        request.allocator.free(resolved.cast());
    }
    if request.is_service && ret == RCL_RET_TOPIC_NAME_INVALID {
        return RCL_RET_SERVICE_NAME_INVALID;
    }
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_node_resolve_name(
    node: *const rcl_node_t,
    input_topic_name: *const c_char,
    allocator: rcl_allocator_t,
    is_service: bool,
    only_expand: bool,
    output_topic_name: *mut *mut c_char,
) -> rcl_ret_t {
    check_arg!(node, RCL_RET_INVALID_ARGUMENT);
    let options = rcl_node_get_options(node);
    if options.is_null() {
        return RCL_RET_ERROR;
    }
    let request = Request {
        local_args: &raw const (*options).arguments,
        global_args: if (*options).use_global_arguments {
            &raw const (*(*node).context).global_arguments
        } else {
            null()
        },
        input: input_topic_name,
        node_name: rcl_node_get_name(node),
        node_namespace: rcl_node_get_namespace(node),
        allocator,
        is_service,
        only_expand,
    };
    resolve_name(&request, output_topic_name)
}
