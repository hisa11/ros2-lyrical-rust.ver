//! `librmw.so` のABI互換実装。
//!
//! RMW実装とrclが共有するデータ構造の初期化・複製・破棄と、名前の検証を受け持つ。通信は含まない。
//! 関数の意味・戻り値・エラー文は upstream の `rmw` 7.10 に合わせる。意図的に変えた点は
//! `docs/DEVIATIONS.md` に列挙してある。
//!
//! 全ての `extern "C"` 関数の前提は upstream のヘッダと同じで、ポインタ引数は「null、または
//! ヘッダの契約どおり有効な領域を指す」とする。null検査はupstreamが行う箇所に加え、
//! 行わずに落ちていた箇所でも安全側に倒す。

mod allocators;
mod discovery_options;
mod endpoint_info;
mod message_sequence;
mod names_and_types;
mod network_flow;
mod options;
mod qos;
mod time;
mod util;
mod validate;

use ros2_abi::rmw::*;

macro_rules! zero_initialized {
    ($($name:ident -> $ty:ty;)*) => {$(
        #[unsafe(no_mangle)]
        pub extern "C-unwind" fn $name() -> $ty {
            <$ty>::ZERO
        }
    )*};
}

zero_initialized! {
    rmw_get_zero_initialized_content_filter_options -> rmw_subscription_content_filter_options_t;
    rmw_get_zero_initialized_context -> rmw_context_t;
    rmw_get_zero_initialized_discovery_options -> rmw_discovery_options_t;
    rmw_get_zero_initialized_event -> rmw_event_t;
    rmw_get_zero_initialized_init_options -> rmw_init_options_t;
    rmw_get_zero_initialized_message_info -> rmw_message_info_t;
    rmw_get_zero_initialized_message_info_sequence -> rmw_message_info_sequence_t;
    rmw_get_zero_initialized_message_sequence -> rmw_message_sequence_t;
    rmw_get_zero_initialized_names_and_types -> rmw_names_and_types_t;
    rmw_get_zero_initialized_network_flow_endpoint -> rmw_network_flow_endpoint_t;
    rmw_get_zero_initialized_network_flow_endpoint_array -> rmw_network_flow_endpoint_array_t;
    rmw_get_zero_initialized_security_options -> rmw_security_options_t;
    rmw_get_zero_initialized_service_endpoint_info -> rmw_service_endpoint_info_t;
    rmw_get_zero_initialized_service_endpoint_info_array -> rmw_service_endpoint_info_array_t;
    rmw_get_zero_initialized_topic_endpoint_info -> rmw_topic_endpoint_info_t;
    rmw_get_zero_initialized_topic_endpoint_info_array -> rmw_topic_endpoint_info_array_t;
}
