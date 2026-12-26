// 無改造の rclcpp を通した、利用者から見える速さ。RMW は RMW_IMPLEMENTATION に従う。
// libs: -lrclcpp -llibstatistics_collector -ltracetools -lrcl -lrmw -lrcutils -lrosidl_runtime_c -lrcl_interfaces__rosidl_typesupport_cpp -lstd_msgs__rosidl_typesupport_cpp -lstd_srvs__rosidl_typesupport_cpp -lstatistics_msgs__rosidl_typesupport_cpp
#include <chrono>
#include <memory>
#include <string>
#include <vector>

#include <rclcpp/rclcpp.hpp>
#include <std_msgs/msg/string.hpp>
#include <std_srvs/srv/trigger.hpp>

#include "common.h"

using std_msgs::msg::String;
using std_srvs::srv::Trigger;
using namespace std::chrono_literals;

int main(int argc, char ** argv)
{
  if (!freopen("/dev/null", "w", stderr)) {return 1;}
  rclcpp::init(argc, argv);
  {
    auto node = std::make_shared<rclcpp::Node>("bench");
    rclcpp::executors::SingleThreadedExecutor executor;
    executor.add_node(node);

    bool received = false;
    auto publisher = node->create_publisher<String>("ping", 10);
    auto subscription = node->create_subscription<String>(
      "ping", 10, [&](String::ConstSharedPtr) {received = true;});
    auto server = node->create_service<Trigger>(
      "trigger", [](Trigger::Request::ConstSharedPtr, Trigger::Response::SharedPtr) {});
    auto client = node->create_client<Trigger>("trigger");
    while (publisher->get_subscription_count() == 0 || !client->service_is_ready()) {
      executor.spin_some();
    }

    String message;
    message.data = "hello";
    BENCH("pubsub", received = false; publisher->publish(message);
      while (!received) {executor.spin_once(1s);});
    BENCH("service_call",
      auto future = client->async_send_request(std::make_shared<Trigger::Request>());
      if (executor.spin_until_future_complete(future, 1s) != rclcpp::FutureReturnCode::SUCCESS) {
        abort();
      });
    BENCH("log_info", RCLCPP_INFO(node->get_logger(), "value %d", 1));
    BENCH("log_debug_disabled", RCLCPP_DEBUG(node->get_logger(), "value %d", 1));
    node->declare_parameter("p", 1);
    BENCH("get_parameter", if (node->get_parameter("p").as_int() != 1) {abort();});
    BENCH("node_create", rclcpp::Node("temporary"));
    BENCH("clock_now", (void)node->now());

    std::vector<rclcpp::SubscriptionBase::SharedPtr> subscriptions;
    std::vector<rclcpp::TimerBase::SharedPtr> timers;
    for (int i = 0; i < 50; i++) {
      subscriptions.push_back(
        node->create_subscription<String>(
          "idle" + std::to_string(i), 10, [](String::ConstSharedPtr) {}));
      timers.push_back(node->create_wall_timer(1h, [] {}));
    }
    executor.spin_some();
    BENCH("pubsub_among_50subs_50timers", received = false; publisher->publish(message);
      while (!received) {executor.spin_once(1s);});
  }
  rclcpp::shutdown();
  return 0;
}
