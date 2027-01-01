"""在电脑上扮演手机，给运行中的「传个信」回复相同序号的 pong。"""

import argparse
import json

from velalab import Host

PACKAGE = "org.velalab.ping"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("instance", help="velalab emulator list 中的实例标识")
    args = parser.parse_args()
    link = Host().device(args.instance).session().interconnect
    cursor = link.history(PACKAGE).cursor
    with link.subscribe(PACKAGE, cursor=cursor) as stream:
        link.set_peer(PACKAGE, "connected")
        print("请在手表上点「发给手机」。按 Ctrl+C 结束。", flush=True)
        try:
            for batch in stream:
                if batch.missed:
                    raise RuntimeError(f"错过了 {batch.missed} 条消息")
                for msg in batch.messages:
                    if msg.direction != "from_device":
                        continue
                    request = json.loads(msg.data)
                    if request["type"] == "ping":
                        reply = {"type": "pong", "seq": request["seq"]}
                        link.send(PACKAGE, json.dumps(reply).encode())
                        print("收到", request, "回复", reply, flush=True)
        finally:
            link.set_peer(PACKAGE, "disconnected")


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        pass
