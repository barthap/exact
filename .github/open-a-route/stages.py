"""Signed begin/end pairs use the same clock as the ruler in the movie.

Times are seconds. A span includes its children. The four per-row
subtotals that follow an update are wall times inside that update.
The CPU clock belongs to the main thread.
"""
import math

SPANS = ("posted", "run", "take", "sessionTake", "apply", "beforeWaiting",
         "layout", "ack", "snapshot", "entries", "update", "mount", "access", "bars")
PARTS = ("create", "style", "label", "earlyMount")
PARENT = dict(run="posted", sessionTake="take", layout="beforeWaiting", ack="beforeWaiting",
              **dict.fromkeys(SPANS[8:], "apply"))


def stages(events, marked):
    samples, stack, spans = [], [], []
    previous, previous_cpu = 0, 0
    pending = lift = None
    for kind, main, at, end, cpu, tag, revision, count, seconds in events:
        if kind == 1 and lift is None:
            lift = at
        if kind != 8:
            continue
        assert marked, "internal marks on a clean build"
        assert main == 1 and all(map(math.isfinite, (at, end, cpu, tag, revision, count, seconds)))
        assert 0 < at <= end and at >= previous and cpu >= previous_cpu, "clocks"
        previous, previous_cpu = end, cpu
        t, rev, n = int(tag), int(revision), int(count)
        assert (t, rev, n) == (tag, revision, count) and 0 <= rev < 2**53 and 0 <= n < 2**53
        if len(samples) < 64:
            assert (t, rev, n, seconds) == (0, 0, len(samples), 0), "calibration"
            samples.append([at, end, cpu])
        elif pending is not None:
            parts = pending["parts"]
            assert (t, rev) == (101 + len(parts), pending["revision"]), "subtotal"
            assert 0 <= seconds <= pending["through"] - pending["at"] and (n or seconds == 0)
            parts[PARTS[len(parts)]] = dict(count=n, seconds=seconds)
            if len(parts) == len(PARTS):
                pending = None
        else:
            assert 1 <= abs(t) <= len(SPANS) and seconds == 0, f"tag {t}"
            assert abs(t) > 4 or rev == 0, f"revision of {t}"
            name = SPANS[abs(t) - 1]
            if t > 0:
                parent = stack[-1] if stack else None
                if name in PARENT:
                    assert parent is not None and spans[parent]["name"] == PARENT[name], f"parent of {name}"
                    assert spans[parent]["revision"] == rev
                assert n == 0 or name in {"apply", "update", "entries", "mount", "access"}
                stack.append(len(spans))
                spans.append(dict(name=name, parent=parent, revision=rev, count=n, at=at, sampled=end, cpu=cpu))
            else:
                assert stack, f"unopened {name}"
                span = spans[stack.pop()]
                assert (span["name"], span["revision"]) == (name, rev), f"closing {name}"
                elapsed, ran = end - span["at"], cpu - span["cpu"]
                assert 0 <= ran <= elapsed + 1e-5, f"CPU time in {name}"
                span.update(end=at, through=end, cpu=ran)
                if name == "update":
                    span.update(views=n, parts={})
                    pending = span
                else:
                    assert n == (span["count"] if name == "entries" else 0)
    assert lift is not None and not stack and pending is None, "incomplete trace"
    if marked:
        assert len(samples) == 64, "no calibration"
        after = {s["name"] for s in spans if s["at"] >= lift}
        assert {"apply", "update"} <= after, "no draw after lift"
    return dict(marked=marked, samples=samples, delivered=lift, spans=spans)
