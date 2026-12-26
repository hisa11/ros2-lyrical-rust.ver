"""公式のデモに無い種類のノード。rclpy だけで書く。"""
import sys
import time

import rclpy
from rclpy.action import ActionClient, ActionServer, CancelResponse
from rclpy.callback_groups import ReentrantCallbackGroup
from rclpy.executors import ExternalShutdownException, MultiThreadedExecutor
from rclpy.lifecycle import Node as LifecycleNode, TransitionCallbackReturn
from rclpy.node import Node


def spin(node):
    print("ready", flush=True)
    executor = MultiThreadedExecutor(4)
    executor.add_node(node)
    executor.spin()


def action_server():
    from test_msgs.action import Fibonacci

    def execute(goal):
        sequence = [0, 1]
        while len(sequence) < goal.request.order:
            if goal.is_cancel_requested:
                goal.canceled()
                return Fibonacci.Result(sequence=sequence)
            sequence.append(sequence[-1] + sequence[-2])
            goal.publish_feedback(Fibonacci.Feedback(sequence=sequence))
            time.sleep(0.1)
        goal.succeed()
        return Fibonacci.Result(sequence=sequence)

    node = Node("fibonacci_server")
    server = ActionServer(
        node, Fibonacci, "fibonacci", execute, callback_group=ReentrantCallbackGroup(),
        cancel_callback=lambda goal: CancelResponse.ACCEPT,
    )
    spin(node)
    server.destroy()


def action_cancel():
    from action_msgs.msg import GoalStatus
    from test_msgs.action import Fibonacci

    node = Node("fibonacci_canceler")
    client = ActionClient(node, Fibonacci, "fibonacci")
    client.wait_for_server()

    def wait(future):
        rclpy.spin_until_future_complete(node, future)
        return future.result()

    handle = wait(client.send_goal_async(Fibonacci.Goal(order=40)))
    wait(handle.cancel_goal_async())
    print("canceled:", wait(handle.get_result_async()).status == GoalStatus.STATUS_CANCELED, flush=True)


def lifecycle_node():
    class Managed(LifecycleNode):
        def on_configure(self, state):
            return TransitionCallbackReturn.SUCCESS

        def on_cleanup(self, state):
            return TransitionCallbackReturn.SUCCESS

    spin(Managed("managed"))


def fast_clock():
    from rosgraph_msgs.msg import Clock

    node = Node("fast_clock")
    publisher = node.create_publisher(Clock, "/clock", 10)
    start = time.monotonic()

    def tick():
        now = 1000 + (time.monotonic() - start) * 10
        message = Clock()
        message.clock.sec = int(now)
        message.clock.nanosec = int(now % 1 * 1e9)
        publisher.publish(message)

    timer = node.create_timer(0.005, tick)
    spin(node)
    timer.cancel()


def sim_timer():
    node = Node("sim_timer")
    ticks = []

    def tick():
        ticks.append(time.monotonic())
        print(f"tick {len(ticks) - 1} wall={ticks[-1] - ticks[0]:.3f}", flush=True)

    timer = node.create_timer(1.0, tick)
    spin(node)
    timer.cancel()


if __name__ == "__main__":
    rclpy.init(args=sys.argv)
    try:
        globals()[sys.argv[1]]()
    except (KeyboardInterrupt, ExternalShutdownException):
        pass
    finally:
        rclpy.try_shutdown()
