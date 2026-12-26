"""poolprobe worker: N parallel tool round trips against the pool, plus a ping sampler. Called by poolprobe (never run by hand:
the key reaches it in the POOLPROBE_KEY environment variable). argv: base, jobs, models (comma list), out file."""
import json
import os
import ssl
import statistics
import sys
import threading
import time
import urllib.error
import urllib.request

base, njobs, models, out = sys.argv[1], int(sys.argv[2]), sys.argv[3].split(","), sys.argv[4]
auth = "Bearer " + os.environ["POOLPROBE_KEY"]
ctx = ssl.create_default_context()
TOOL = {"type": "function", "function": {"name": "add", "description": "Add two integers and return the sum.",
        "parameters": {"type": "object", "properties": {"a": {"type": "integer"}, "b": {"type": "integer"}}, "required": ["a", "b"]}}}


def post(body, timeout=120):
    req = urllib.request.Request(base + "/v1/chat/completions", data=json.dumps(body).encode(), method="POST",
                                 headers={"content-type": "application/json", "authorization": auth, "user-agent": "curl/8"})
    t0 = time.time()
    try:
        with urllib.request.urlopen(req, timeout=timeout, context=ctx) as r:
            raw = r.read()
            return r.status, json.loads(raw), r.headers, time.time() - t0
    except urllib.error.HTTPError as e:
        txt = e.read().decode("utf-8", "replace")[:300]
        return e.code, {"error": txt}, e.headers, time.time() - t0
    except Exception as e:  # timeout, reset, tls
        return 0, {"error": f"{type(e).__name__}: {e}"[:300]}, {}, time.time() - t0


def job(i, model, barrier, results):
    barrier.wait()
    rec = {"job": i, "model": model, "ok": False, "tool_ok": False, "answer_ok": False}
    a, b = 17 + i, 25 + 2 * i
    msgs = [{"role": "user", "content": f"Call the tool add with a={a} and b={b}, then tell me the sum in one short sentence."}]
    st, js, hd, dt = post({"model": model, "messages": msgs, "tools": [TOOL], "max_tokens": 400})
    rec.update(status1=st, t1=round(dt, 2), routed=(hd.get("X-Routed-Via") if hd else None))
    calls = None
    try:
        calls = js["choices"][0]["message"].get("tool_calls")
    except Exception:
        rec["err1"] = str(js.get("error", js))[:200]
    if calls:
        rec["tool_ok"] = True
        m = js["choices"][0]["message"]
        msgs2 = msgs + [{"role": "assistant", "content": m.get("content"), "tool_calls": calls},
                        {"role": "tool", "tool_call_id": calls[0]["id"], "content": str(a + b)}]
        st, js2, hd2, dt2 = post({"model": model, "messages": msgs2, "tools": [TOOL], "max_tokens": 400})
        rec.update(status2=st, t2=round(dt2, 2), routed2=(hd2.get("X-Routed-Via") if hd2 else None))
        try:
            txt = js2["choices"][0]["message"].get("content") or ""
            rec["answer_ok"] = str(a + b) in txt
        except Exception:
            rec["err2"] = str(js2.get("error", js2))[:200]
    elif "err1" not in rec:
        rec["err1"] = "no tool call: " + str((js["choices"][0]["message"].get("content") or ""))[:120]
    rec["ok"] = rec["tool_ok"] and rec["answer_ok"]
    results.append(rec)


pings, stop = [], threading.Event()


def pinger():
    while not stop.is_set():
        t0 = time.time()
        try:
            urllib.request.urlopen(urllib.request.Request(base + "/api/ping", headers={"user-agent": "curl/8"}), timeout=30, context=ctx).read()
            pings.append(time.time() - t0)
        except Exception:
            pings.append(30.0)
        stop.wait(0.5)


def pct(xs, p):
    xs = sorted(xs)
    return xs[min(len(xs) - 1, int(round(p * (len(xs) - 1))))] if xs else float("nan")


results, barrier = [], threading.Barrier(njobs + 1)
pt = threading.Thread(target=pinger, daemon=True)
pt.start()
time.sleep(1.5)  # a quiet-pool ping baseline before the burst
ths = [threading.Thread(target=job, args=(i, models[i % len(models)], barrier, results)) for i in range(njobs)]
for t in ths:
    t.start()
t_start = time.time()
barrier.wait()
for t in ths:
    t.join()
wall = time.time() - t_start
time.sleep(1.0)
stop.set()
pt.join(timeout=5)
with open(out, "w") as f:
    for r in sorted(results, key=lambda r: r["job"]):
        f.write(json.dumps(r) + "\n")
ok = sum(r["ok"] for r in results)
t1 = [r["t1"] for r in results if "t1" in r]
t2 = [r["t2"] for r in results if "t2" in r]
print(f"jobs={njobs} ok={ok} tool_ok={sum(r['tool_ok'] for r in results)} wall={wall:.1f}s "
      f"call1 p50={pct(t1, .5):.1f}s p95={pct(t1, .95):.1f}s max={max(t1, default=0):.1f}s "
      f"call2 p50={pct(t2, .5):.1f}s p95={pct(t2, .95):.1f}s max={max(t2, default=0):.1f}s "
      f"ping n={len(pings)} p50={pct(pings, .5)*1000:.0f}ms p95={pct(pings, .95)*1000:.0f}ms max={max(pings, default=0)*1000:.0f}ms")
by = {}
for r in results:
    d = by.setdefault(r["model"], [0, 0, []])
    d[0] += 1
    d[1] += r["ok"]
    if not r["ok"]:
        d[2].append(str(r.get("err1") or r.get("err2") or f"s{r.get('status1')}/{r.get('status2')}")[:90])
for m, (n, k, errs) in sorted(by.items()):
    print(f"  {m}: {k}/{n}" + (f"  errors: {sorted(set(errs))[:3]}" if errs else ""))
print("out:", out)
