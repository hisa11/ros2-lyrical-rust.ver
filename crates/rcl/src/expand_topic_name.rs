//! トピック名の展開（`rcl/expand_topic_name.h`）
use core::ffi::{CStr, c_char};
use core::ptr::{null, null_mut};
use ros2_abi::rcl::*;
use ros2_abi::rcl_impl::rcl_convert_rmw_ret_to_rcl_ret;
use ros2_abi::rcutils::*;
use ros2_abi::rmw::*;
use ros2_abi::{can_set_msg_and_return_with, check_arg, set_error, set_error_fmt, write_stderr};

/// `rcutils_format_string` の上限。これより長い名前は切れる。
const FORMAT_LIMIT: usize = 2048;

unsafe fn validate(
    input_topic_name: *const c_char,
    node_name: *const c_char,
    node_namespace: *const c_char,
) -> rcl_ret_t {
    let mut result = RCL_TOPIC_NAME_VALID;
    let ret = rcl_validate_topic_name(input_topic_name, &raw mut result, null_mut());
    if ret != RCL_RET_OK {
        return ret;
    }
    if result != RCL_TOPIC_NAME_VALID {
        set_error!(CStr::from_ptr(rcl_topic_name_validation_result_string(result)));
        return RCL_RET_TOPIC_NAME_INVALID;
    }
    let ret = rmw_validate_node_name(node_name, &raw mut result, null_mut());
    if ret != RMW_RET_OK {
        forward_error!();
        return rcl_convert_rmw_ret_to_rcl_ret(ret);
    }
    if result != RMW_NODE_NAME_VALID {
        set_error!(CStr::from_ptr(rmw_node_name_validation_result_string(result)));
        return RCL_RET_NODE_INVALID_NAME;
    }
    let ret = rmw_validate_namespace(node_namespace, &raw mut result, null_mut());
    if ret != RMW_RET_OK {
        forward_error!();
        return rcl_convert_rmw_ret_to_rcl_ret(ret);
    }
    if result != RMW_NAMESPACE_VALID {
        set_error!(CStr::from_ptr(rmw_namespace_validation_result_string(result)));
        return RCL_RET_NODE_INVALID_NAMESPACE;
    }
    RCL_RET_OK
}

struct Expansion<'a> {
    input: *const c_char,
    node_name: *const c_char,
    node_namespace: *const c_char,
    substitutions: *const rcutils_string_map_t,
    allocator: &'a rcl_allocator_t,
    /// 途中結果。まだ何も置き換えていなければnull。
    output: *mut c_char,
}

impl Expansion<'_> {
    fn current(&self) -> *const c_char {
        if self.output.is_null() { self.input } else { self.output }
    }

    unsafe fn starts_with(&self, byte: u8) -> bool {
        *self.current() as u8 == byte
    }

    /// 途中結果を取り替え、前のものを解放する。
    unsafe fn replace(&mut self, output: *mut c_char) -> bool {
        if !self.output.is_null() {
            self.allocator.free(self.output.cast());
        }
        self.output = output;
        !output.is_null()
    }

    /// 名前空間が `/` だけなら、区切りの `/` を足さない。
    unsafe fn is_root(&self) -> bool {
        CStr::from_ptr(self.node_namespace).count_bytes() == 1
    }

    unsafe fn expand_tilde(&mut self) -> rcl_ret_t {
        let output = rcutils_format_string_limit(
            *self.allocator,
            FORMAT_LIMIT,
            if self.is_root() { c"%s%s%s" } else { c"%s/%s%s" }.as_ptr(),
            self.node_namespace,
            self.node_name,
            self.input.add(1),
        );
        if !self.replace(output) {
            set_error!(c"failed to allocate memory for output topic");
            return RCL_RET_BAD_ALLOC;
        }
        RCL_RET_OK
    }

    unsafe fn make_absolute(&mut self) -> rcl_ret_t {
        let output = rcutils_format_string_limit(
            *self.allocator,
            FORMAT_LIMIT,
            if self.is_root() { c"%s%s" } else { c"%s/%s" }.as_ptr(),
            self.node_namespace,
            self.current(),
        );
        if !self.replace(output) {
            set_error!(c"failed to allocate memory for output topic");
            return RCL_RET_BAD_ALLOC;
        }
        RCL_RET_OK
    }

    /// 最初の `{...}` を、同じものが他にもあればまとめて置き換える。無くなったら `None`。
    unsafe fn substitute_next(&mut self) -> Option<rcl_ret_t> {
        let text = CStr::from_ptr(self.current()).to_bytes();
        let opening = text.iter().position(|byte| *byte == b'{')?;
        // 入力の括弧は検査済みだが、利用者が渡した置き換え後の文字列は検査されていない。
        // `}` を `{` より後ろから探し、無ければ未知の置換として扱う。
        let rest = &text[opening..];
        let closing = rest.iter().position(|byte| *byte == b'}');
        let braced = closing.map_or(rest, |closing| &rest[..=closing]);
        let replacement = match (closing, braced) {
            (None, _) => null(),
            (_, b"{node}") => self.node_name,
            (_, b"{ns}" | b"{namespace}") => self.node_namespace,
            (Some(closing), _) => {
                let name = braced.as_ptr().add(1).cast();
                rcutils_string_map_getn(self.substitutions, name, closing - 1)
            }
        };

        let braced = rcutils_strndup(braced.as_ptr().cast(), braced.len(), *self.allocator);
        if replacement.is_null() {
            if braced.is_null() {
                write_stderr!(c"failed to allocate memory for unmatched substitution\n");
            } else {
                set_error_fmt!(c"unknown substitution: %s", braced);
            }
            self.allocator.free(braced.cast());
            return Some(RCL_RET_UNKNOWN_SUBSTITUTION);
        }
        if braced.is_null() {
            rcutils_reset_error();
            set_error!(c"failed to allocate memory for substitution");
            return Some(RCL_RET_BAD_ALLOC);
        }
        let output = rcutils_repl_str(self.current(), braced, replacement, self.allocator);
        self.allocator.free(braced.cast());
        if !self.replace(output) {
            rcutils_reset_error();
            set_error!(c"failed to allocate memory for expanded topic");
            return Some(RCL_RET_BAD_ALLOC);
        }
        Some(RCL_RET_OK)
    }

    unsafe fn run(&mut self) -> rcl_ret_t {
        if self.starts_with(b'~') {
            let ret = self.expand_tilde();
            if ret != RCL_RET_OK {
                return ret;
            }
        }
        while let Some(ret) = self.substitute_next() {
            if ret != RCL_RET_OK {
                return ret;
            }
        }
        if !self.starts_with(b'/') {
            return self.make_absolute();
        }
        if self.output.is_null() {
            self.output = rcutils_strdup(self.input, *self.allocator);
            if self.output.is_null() {
                rcutils_reset_error();
                set_error!(c"failed to allocate memory for output topic");
                return RCL_RET_BAD_ALLOC;
            }
        }
        RCL_RET_OK
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_expand_topic_name(
    input_topic_name: *const c_char,
    node_name: *const c_char,
    node_namespace: *const c_char,
    substitutions: *const rcutils_string_map_t,
    allocator: rcl_allocator_t,
    output_topic_name: *mut *mut c_char,
) -> rcl_ret_t {
    can_set_msg_and_return_with!(RCL_RET_INVALID_ARGUMENT);
    can_set_msg_and_return_with!(RCL_RET_TOPIC_NAME_INVALID);
    can_set_msg_and_return_with!(RCL_RET_NODE_INVALID_NAME);
    can_set_msg_and_return_with!(RCL_RET_NODE_INVALID_NAMESPACE);
    can_set_msg_and_return_with!(RCL_RET_UNKNOWN_SUBSTITUTION);
    can_set_msg_and_return_with!(RCL_RET_BAD_ALLOC);
    check_arg!(input_topic_name, RCL_RET_INVALID_ARGUMENT);
    check_arg!(node_name, RCL_RET_INVALID_ARGUMENT);
    check_arg!(node_namespace, RCL_RET_INVALID_ARGUMENT);
    check_arg!(substitutions, RCL_RET_INVALID_ARGUMENT);
    check_arg!(output_topic_name, RCL_RET_INVALID_ARGUMENT);
    let ret = validate(input_topic_name, node_name, node_namespace);
    if ret != RCL_RET_OK {
        return ret;
    }

    let mut expansion = Expansion {
        input: input_topic_name,
        node_name,
        node_namespace,
        substitutions,
        allocator: &allocator,
        output: null_mut(),
    };
    let ret = expansion.run();
    if ret != RCL_RET_OK {
        expansion.replace(null_mut());
    }
    *output_topic_name = expansion.output;
    ret
}

#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn rcl_get_default_topic_name_substitutions(
    string_map: *mut rcutils_string_map_t,
) -> rcl_ret_t {
    check_arg!(string_map, RCL_RET_INVALID_ARGUMENT);
    // 既定の置換は今のところ無い。
    RCL_RET_OK
}
