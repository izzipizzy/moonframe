"""One warm process provider per launch. Rank synthetic issue titles on demand."""
import ctypes
import json
import os
import sys
import time

clock = ctypes.CDLL("/System/Library/Frameworks/QuartzCore.framework/QuartzCore").CACurrentMediaTime
clock.restype = ctypes.c_double


def now():
    return int(clock() * 1e6)


def run(log):
    ticket = str(os.getpid())
    categories = ("render", "layout", "paint", "input", "search")
    issues = [(f"{categories[i % 5]} failure {i}", i * 37 % 1009, i) for i in range(81920)]
    ready = dict(ticket=ticket, phase="ready")
    print(json.dumps(dict(pid=os.getpid(), parent=os.getppid(), ready=ready,
                          anchor=[now(), time.time_ns() // 1000, now()])), file=log, flush=True)
    print(json.dumps(ready), flush=True)
    for line in sys.stdin:
        received = now()
        request = json.loads(line)
        query = request["message"]["query"]
        cpu = time.process_time_ns()
        start = now()
        hits = sorted((-score, i) for title, score, i in issues if query in title)
        result = dict(ticket=request["message"]["ticket"], phase="done", count=len(hits),
                      ids=[i for _, i in hits[:10]])
        finish = now()
        elapsed = time.process_time_ns() - cpu
        print(json.dumps(result), flush=True)
        published = now()
        print(json.dumps(dict(received=received, request=request, start=start, finish=finish,
                              cpu_ns=elapsed, published=published, result=result)), file=log, flush=True)


if __name__ == "__main__":
    with open(os.environ["MF_SEARCH_TRACE"], "a") as trace:
        run(trace)
