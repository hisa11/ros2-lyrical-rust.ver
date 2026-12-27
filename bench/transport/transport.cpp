// 送ってから受け取るまでの時間を、送り方と大きさごとに測る。
//   transport layers              1スレッドで送って受ける。layers.so を LD_PRELOAD すると rclcpp / rcl / RMW の内訳も出す
//   transport same <copy|move>    同じプロセスの2ノード間（copy: 普通の送信、move: プロセス内通信で所有権を渡す）
//   transport receive / send <copy|loan>   別プロセス（loan: 共有メモリの上に直接書く）
#include <dlfcn.h>

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstring>
#include <memory>
#include <string>
#include <thread>
#include <vector>

#include "rclcpp/rclcpp.hpp"
#include "transport_bench/msg/large.hpp"
#include "transport_bench/msg/medium.hpp"
#include "transport_bench/msg/small.hpp"

using namespace std::chrono_literals;
using transport_bench::msg::Large;
using transport_bench::msg::Medium;
using transport_bench::msg::Small;

static int64_t now()
{
  return std::chrono::steady_clock::now().time_since_epoch().count();
}

static double percentile(std::vector<int64_t> & values, double p)
{
  if (values.empty()) {return 0;}
  std::sort(values.begin(), values.end());
  return values[static_cast<size_t>(p * (values.size() - 1))] / 1000.0;
}

static const auto QOS = rclcpp::QoS(5).reliable();

template<class T>
static void layers(const char * size)
{
  auto node = std::make_shared<rclcpp::Node>("layers");
  auto publisher = node->create_publisher<T>(std::string("layers_") + size, QOS);
  bool received = false;
  auto subscription = node->create_subscription<T>(
    std::string("layers_") + size, QOS, [&](typename T::ConstSharedPtr) {received = true;});
  rclcpp::executors::SingleThreadedExecutor executor;
  executor.add_node(node);
  auto message = std::make_unique<T>();
  auto times = static_cast<int64_t *>(dlsym(RTLD_DEFAULT, "layer_time"));
  std::vector<int64_t> total, rcl, rmw;
  int count = sizeof(T) > 100000 ? 600 : 6000;
  for (int i = 0; i < count; ++i) {
    int64_t before[2] = {times ? times[0] : 0, times ? times[1] : 0};
    int64_t start = now();
    received = false;
    publisher->publish(*message);
    while (!received) {executor.spin_once(1s);}
    int64_t end = now();
    if (i < count / 5) {continue;}
    total.push_back(end - start);
    if (times) {rcl.push_back(times[0] - before[0]); rmw.push_back(times[1] - before[1]);}
  }
  double t = percentile(total, 0.5), r = percentile(rcl, 0.5), m = percentile(rmw, 0.5);
  if (times) {
    std::printf("%-7s 全体 %8.2f us  rclcpp %6.2f  コア層 %6.2f (%.1f%%)  RMW %8.2f (%.1f%%)\n",
      size, t, t - r, r - m, 100 * (r - m) / t, m, 100 * m / t);
  } else {
    std::printf("%-7s 全体 %8.2f us\n", size, t);
  }
}

template<class T>
static void same(const char * size, bool move)
{
  auto options = rclcpp::NodeOptions().use_intra_process_comms(move);
  auto from = std::make_shared<rclcpp::Node>("from", options);
  auto to = std::make_shared<rclcpp::Node>("to", options);
  std::vector<int64_t> late;
  auto subscription = to->create_subscription<T>(
    std::string("same_") + size, QOS, [&](std::unique_ptr<T> message) {late.push_back(now() - message->stamp);});
  auto publisher = from->create_publisher<T>(std::string("same_") + size, QOS);
  rclcpp::executors::SingleThreadedExecutor executor;
  executor.add_node(to);
  std::thread spinner([&] {executor.spin();});
  std::this_thread::sleep_for(300ms);
  for (int i = 0; i < 500; ++i) {
    auto message = std::make_unique<T>();
    message->stamp = now();
    if (move) {publisher->publish(std::move(message));} else {publisher->publish(*message);}
    std::this_thread::sleep_for(4ms);
  }
  executor.cancel();
  spinner.join();
  std::printf("%-7s %-5s 中央 %8.1f us  99%% %8.1f us  受信 %zu/500\n",
    size, move ? "move" : "copy", percentile(late, 0.5), percentile(late, 0.99), late.size());
}

template<class T>
static void send(rclcpp::Node::SharedPtr node, const char * size, bool loan)
{
  auto publisher = node->create_publisher<T>(std::string("other_") + size, QOS);
  while (publisher->get_subscription_count() == 0) {std::this_thread::sleep_for(20ms);}
  std::this_thread::sleep_for(300ms);
  if (loan && !publisher->can_loan_messages()) {
    std::printf("%-7s この RMW は loan できない\n", size);
    return;
  }
  auto message = std::make_unique<T>();
  for (int i = 0; i < 500; ++i) {
    if (loan) {
      auto loaned = publisher->borrow_loaned_message();
      loaned.get().stamp = now();
      publisher->publish(std::move(loaned));
    } else {
      message->stamp = now();
      publisher->publish(*message);
    }
    std::this_thread::sleep_for(4ms);
  }
  publisher->wait_for_all_acked(1s);
  std::this_thread::sleep_for(200ms);
}

struct Receiver
{
  std::vector<rclcpp::SubscriptionBase::SharedPtr> subscriptions;
  std::vector<int64_t> late[3];
  template<class T>
  void add(rclcpp::Node::SharedPtr node, const char * size, int slot)
  {
    subscriptions.push_back(node->create_subscription<T>(
      std::string("other_") + size, QOS,
      [this, slot](typename T::ConstSharedPtr message) {late[slot].push_back(now() - message->stamp);}));
  }
};

int main(int argc, char ** argv)
{
  rclcpp::init(argc, argv);
  std::string mode = argc > 1 ? argv[1] : "", how = argc > 2 ? argv[2] : "";
  if (mode == "layers") {
    layers<Small>("1KB");
    layers<Medium>("64KB");
    layers<Large>("1MB");
  } else if (mode == "same") {
    same<Small>("1KB", how == "move");
    same<Medium>("64KB", how == "move");
    same<Large>("1MB", how == "move");
  } else if (mode == "send") {
    auto node = std::make_shared<rclcpp::Node>("send");
    send<Small>(node, "1KB", how == "loan");
    send<Medium>(node, "64KB", how == "loan");
    send<Large>(node, "1MB", how == "loan");
  } else if (mode == "receive") {
    auto node = std::make_shared<rclcpp::Node>("receive");
    Receiver receiver;
    receiver.add<Small>(node, "1KB", 0);
    receiver.add<Medium>(node, "64KB", 1);
    receiver.add<Large>(node, "1MB", 2);
    rclcpp::spin(node);
    const char * sizes[] = {"1KB", "64KB", "1MB"};
    for (int i = 0; i < 3; ++i) {
      auto & late = receiver.late[i];
      if (late.empty()) {continue;}
      size_t received = late.size();
      std::printf("%-7s 中央 %8.1f us  99%% %8.1f us  受信 %zu/500\n",
        sizes[i], percentile(late, 0.5), percentile(late, 0.99), received);
    }
  } else {
    return 2;
  }
  rclcpp::shutdown();
  return 0;
}
