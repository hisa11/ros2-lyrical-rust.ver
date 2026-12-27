// 動いている最中の操作ごとに、「n回目のメモリ確保だけ失敗」を n=1 から順に全部試す。
//   nomem <core|any|first> <操作> <最初のn>   （allocfail.so を LD_PRELOAD しておく）
//   first は、プロセスで最初の1回の操作で失敗させて終わる（core と同じ範囲の確保）。最初だけの確保があるため。
// 1行ずつ "begin <n>" → "<結果>" を出すので、落ちたときは最後の begin で場所が分かる。
// 失敗のあと、失敗なしで同じ操作がまたできるかも確かめる。
// libs: -lrclcpp -lrclcpp_action -lrclcpp_lifecycle -lrcl_action -lrcl_lifecycle -llibstatistics_collector -ltracetools -lrcl -lrmw -lrcutils -lrosidl_runtime_c -lrcl_interfaces__rosidl_typesupport_cpp -lstd_msgs__rosidl_typesupport_cpp -lexample_interfaces__rosidl_typesupport_cpp -lstatistics_msgs__rosidl_typesupport_cpp -llifecycle_msgs__rosidl_typesupport_cpp -laction_msgs__rosidl_typesupport_cpp -ldl
#include <dlfcn.h>
#include <unistd.h>

#include <cstdio>
#include <functional>
#include <map>
#include <memory>
#include <string>
#include <thread>

#include <example_interfaces/action/fibonacci.hpp>
#include <example_interfaces/srv/add_two_ints.hpp>
#include <rclcpp/rclcpp.hpp>
#include <rclcpp_action/rclcpp_action.hpp>
#include <rclcpp_lifecycle/lifecycle_node.hpp>
#include <rcutils/logging.h>
#include <std_msgs/msg/string.hpp>

using namespace std::chrono_literals;
using AddTwoInts = example_interfaces::srv::AddTwoInts;
using Fibonacci = example_interfaces::action::Fibonacci;
using String = std_msgs::msg::String;

static void (* arm)(long, int);
static long (* disarm)();

struct Operation
{
  std::function<void()> prepare;  // 失敗させない準備
  std::function<void()> act;      // ここで失敗させる
};

int main(int argc, char ** argv)
{
  arm = reinterpret_cast<void (*)(long, int)>(dlsym(RTLD_DEFAULT, "allocfail_arm"));
  disarm = reinterpret_cast<long (*)()>(dlsym(RTLD_DEFAULT, "allocfail_disarm"));
  if (argc < 4 || !arm) {std::fprintf(stderr, "usage: LD_PRELOAD=allocfail.so nomem core|any|first operation n\n"); return 2;}
  const bool first = std::string(argv[1]) == "first", core = first || std::string(argv[1]) == "core";
  const std::string name = argv[2];
  rclcpp::init(0, nullptr);

  auto node = std::make_shared<rclcpp::Node>("nomem");
  auto other = std::make_shared<rclcpp::Node>("other");
  auto publisher = other->create_publisher<String>("text", 10);
  int received = 0, fired = 0, answered = 0;
  auto subscription = node->create_subscription<String>("text", 10, [&](String::ConstSharedPtr) {received++;});
  auto timer = node->create_wall_timer(1ms, [&]() {fired++;});
  auto service = node->create_service<AddTwoInts>(
    "add", [](AddTwoInts::Request::ConstSharedPtr request, AddTwoInts::Response::SharedPtr response) {
      response->sum = request->a + request->b;
    });
  auto client = other->create_client<AddTwoInts>("add");
  auto action_server = rclcpp_action::create_server<Fibonacci>(
    node, "fibonacci",
    [](const auto &, const auto &) {return rclcpp_action::GoalResponse::ACCEPT_AND_EXECUTE;},
    [](const auto &) {return rclcpp_action::CancelResponse::ACCEPT;},
    [](const auto & handle) {handle->succeed(std::make_shared<Fibonacci::Result>());});
  auto action_client = rclcpp_action::create_client<Fibonacci>(other, "fibonacci");
  node->declare_parameter("gain", 0.0);
  rclcpp::executors::SingleThreadedExecutor executor, other_executor;
  executor.add_node(node);
  other_executor.add_node(other);
  client->wait_for_service(5s);
  action_client->wait_for_action_server(5s);
  String text;
  text.data = std::string(100, 'x');
  auto pause = []() {std::this_thread::sleep_for(2ms);};
  auto request = [&]() {
      auto value = std::make_shared<AddTwoInts::Request>();
      client->async_send_request(value, [&](rclcpp::Client<AddTwoInts>::SharedFuture) {answered++;});
    };
  auto nothing = []() {};

  std::map<std::string, Operation> operations = {
    {"publish", {nothing, [&]() {publisher->publish(text);}}},
    {"take", {[&]() {publisher->publish(text); pause();}, [&]() {executor.spin_some();}}},
    {"timer", {pause, [&]() {executor.spin_once(10ms);}}},
    {"service_request", {nothing, request}},
    {"service_answer", {[&]() {request(); pause();}, [&]() {executor.spin_some();}}},
    {"service_receive", {[&]() {request(); pause(); executor.spin_some(); pause();}, [&]() {other_executor.spin_some();}}},
    {"action_send", {nothing, [&]() {action_client->async_send_goal(Fibonacci::Goal());}}},
    {"action_serve", {[&]() {action_client->async_send_goal(Fibonacci::Goal()); pause();}, [&]() {executor.spin_some();}}},
    {"action_receive", {
        [&]() {action_client->async_send_goal(Fibonacci::Goal()); pause(); executor.spin_some(); pause();},
        [&]() {other_executor.spin_some();}}},
    {"log", {nothing, [&]() {RCLCPP_INFO(node->get_logger(), "value %d", received);}}},
    {"log_long", {nothing, [&]() {RCLCPP_INFO(node->get_logger(), "%s", std::string(5000, 'x').c_str());}}},
    {"log_level", {nothing, [&]() {
          static int round = 0;
          std::string logger = "logger." + std::to_string(round++);
          if (rcutils_logging_set_logger_level(logger.c_str(), RCUTILS_LOG_SEVERITY_WARN) != RCUTILS_RET_OK) {
            rcutils_reset_error();
            throw std::runtime_error("set_logger_level");
          }
        }}},
    {"parameter", {nothing, [&]() {node->set_parameter(rclcpp::Parameter("gain", double(fired)));}}},
    {"graph", {nothing, [&]() {node->get_topic_names_and_types(); node->get_node_names(); node->count_publishers("text");}}},
    {"node", {nothing, [&]() {
          auto temporary = std::make_shared<rclcpp::Node>("temporary");
          auto a = temporary->create_publisher<String>("t", 1);
          auto b = temporary->create_subscription<String>("t", 1, [](String::ConstSharedPtr) {});
          auto c = temporary->create_wall_timer(1s, []() {});
        }}},
    {"entities", {nothing, [&]() {
          auto a = node->create_publisher<String>("t", 1);
          auto b = node->create_subscription<String>("t", 1, [](String::ConstSharedPtr) {});
          auto c = node->create_wall_timer(1s, []() {});
          auto d = node->create_service<AddTwoInts>("t", [](AddTwoInts::Request::ConstSharedPtr, AddTwoInts::Response::SharedPtr) {});
          auto e = node->create_client<AddTwoInts>("t");
          auto f = rclcpp_action::create_client<Fibonacci>(node, "t");
        }}},
    {"lifecycle", {nothing, []() {
          rclcpp_lifecycle::LifecycleNode temporary("managed");
          temporary.configure(); temporary.activate(); temporary.deactivate(); temporary.shutdown();
        }}},
    {"executor", {nothing, [&]() {  // wait set を作り直す
          rclcpp::executors::SingleThreadedExecutor temporary;
          auto extra = std::make_shared<rclcpp::Node>("extra");
          temporary.add_node(extra);
          temporary.spin_some();
        }}},
  };
  if (name == "list") {
    for (auto & [key, _] : operations) {std::printf("%s\n", key.c_str());}
    std::fflush(stdout);
    _exit(0);
  }
  auto & operation = operations.at(name);
  for (int warm = 0; warm < 20 && !first; warm++) {operation.prepare(); operation.act();}
  if (std::getenv("NOMEM_WAIT")) {::sleep(5);}  // デバッガを付ける間
  for (long n = std::atol(argv[3]);; n++) {
    std::printf("begin %ld\n", n);
    std::fflush(stdout);
    std::string result = "absorbed";
    operation.prepare();
    arm(n, core);
    try {
      operation.act();
    } catch (const std::bad_alloc &) {
      result = "bad_alloc";
    } catch (const std::exception & e) {
      result = "exception";
    }
    long injected = disarm();
    if (!injected) {std::printf("done\n"); std::fflush(stdout); _exit(0);}
    int tries = 0;
    for (; tries < 5; tries++) {  // 元に戻るか
      try {operation.prepare(); operation.act(); break;} catch (const std::exception &) {}
    }
    std::printf("%s%s\n", result.c_str(), tries == 5 ? " not-recovered" : "");
    std::fflush(stdout);
    if (first) {_exit(0);}
  }
}
