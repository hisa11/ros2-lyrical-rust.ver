//! `rmw/qos_string_conversions.h`
use core::ffi::{CStr, c_char, c_uint};
use core::ptr::null;
use ros2_abi::check_arg;
use ros2_abi::rmw::*;

/// 値と名前の対応。表に無い値の名前はNULL、表に無い名前の値は `$unknown`。
macro_rules! policy_strings {
    ($($to_str:ident, $from_str:ident: $ty:ty, $unknown:ident { $($value:ident = $name:literal,)* })*) => {$(
        #[unsafe(no_mangle)]
        pub extern "C-unwind" fn $to_str(value: $ty) -> *const c_char {
            const NAMES: &[(c_uint, &CStr)] = &[$(($value, $name)),*];
            NAMES.iter().find(|(v, _)| *v == value).map_or(null(), |(_, name)| name.as_ptr())
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C-unwind" fn $from_str(str: *const c_char) -> $ty {
            check_arg!(str, $unknown);
            let str = CStr::from_ptr(str);
            $(if str == $name { return $value; })*
            $unknown
        }
    )*};
}

policy_strings! {
    rmw_qos_policy_kind_to_str, rmw_qos_policy_kind_from_str:
    rmw_qos_policy_kind_t, RMW_QOS_POLICY_INVALID {
        RMW_QOS_POLICY_DURABILITY = c"durability",
        RMW_QOS_POLICY_DEADLINE = c"deadline",
        RMW_QOS_POLICY_LIVELINESS = c"liveliness",
        RMW_QOS_POLICY_RELIABILITY = c"reliability",
        RMW_QOS_POLICY_HISTORY = c"history",
        RMW_QOS_POLICY_LIFESPAN = c"lifespan",
        RMW_QOS_POLICY_DEPTH = c"depth",
        RMW_QOS_POLICY_LIVELINESS_LEASE_DURATION = c"liveliness_lease_duration",
        RMW_QOS_POLICY_AVOID_ROS_NAMESPACE_CONVENTIONS = c"avoid_ros_namespace_conventions",
    }
    rmw_qos_durability_policy_to_str, rmw_qos_durability_policy_from_str:
    rmw_qos_durability_policy_t, RMW_QOS_POLICY_DURABILITY_UNKNOWN {
        RMW_QOS_POLICY_DURABILITY_SYSTEM_DEFAULT = c"system_default",
        RMW_QOS_POLICY_DURABILITY_TRANSIENT_LOCAL = c"transient_local",
        RMW_QOS_POLICY_DURABILITY_VOLATILE = c"volatile",
        RMW_QOS_POLICY_DURABILITY_BEST_AVAILABLE = c"best_available",
    }
    rmw_qos_history_policy_to_str, rmw_qos_history_policy_from_str:
    rmw_qos_history_policy_t, RMW_QOS_POLICY_HISTORY_UNKNOWN {
        RMW_QOS_POLICY_HISTORY_SYSTEM_DEFAULT = c"system_default",
        RMW_QOS_POLICY_HISTORY_KEEP_LAST = c"keep_last",
        RMW_QOS_POLICY_HISTORY_KEEP_ALL = c"keep_all",
    }
    rmw_qos_liveliness_policy_to_str, rmw_qos_liveliness_policy_from_str:
    rmw_qos_liveliness_policy_t, RMW_QOS_POLICY_LIVELINESS_UNKNOWN {
        RMW_QOS_POLICY_LIVELINESS_SYSTEM_DEFAULT = c"system_default",
        RMW_QOS_POLICY_LIVELINESS_AUTOMATIC = c"automatic",
        RMW_QOS_POLICY_LIVELINESS_MANUAL_BY_TOPIC = c"manual_by_topic",
        RMW_QOS_POLICY_LIVELINESS_BEST_AVAILABLE = c"best_available",
    }
    rmw_qos_reliability_policy_to_str, rmw_qos_reliability_policy_from_str:
    rmw_qos_reliability_policy_t, RMW_QOS_POLICY_RELIABILITY_UNKNOWN {
        RMW_QOS_POLICY_RELIABILITY_SYSTEM_DEFAULT = c"system_default",
        RMW_QOS_POLICY_RELIABILITY_RELIABLE = c"reliable",
        RMW_QOS_POLICY_RELIABILITY_BEST_EFFORT = c"best_effort",
        RMW_QOS_POLICY_RELIABILITY_BEST_AVAILABLE = c"best_available",
    }
}
