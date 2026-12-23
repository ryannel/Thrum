"""The time rules of lane.md ("Time"), as a model with no engine in it. Run it to see any case:
even motion is a small spread in `step`, the ticks each picture moves. `answer` is the time from the
picture that takes a press to the one that shows its whole effect. All times are in milliseconds.
The builder turns these cases into the tests of `Pace`."""
import math, random


def run(cost, hz=120, tick=1000 / 60, work=3.0, lead=None, worker=True, seconds=8, noise=0.5):
    random.seed(1)
    step = 1000 / hz                       # display interval
    lead = step if lead is None else lead  # observation to display target
    spare = max(0, step - work - 1)
    pos, newest, sent, speed, late = 0.0, 0, 0, 1.0, 0.0
    out, trips, shown, taken = None, [], [], {}
    vsync, busy, before, missed = 0.0, 0.0, None, 0
    while vsync < seconds * 1000:
        now = max(vsync + random.uniform(0, noise), busy)
        gone = 0 if before is None else min(vsync - before, 1000 / 15)
        before = vsync
        pos += gone * speed / tick
        recent = [t for t in trips if t[0] > now - 1000]
        ticks = sum(t[3] for t in recent) or 1
        typical = sum(t[1] for t in recent) / ticks if recent else 1.0
        slow = sorted((t[1] for t in recent), reverse=True)[1] if len(recent) > 1 else 0
        want = math.ceil(slow / step - 1e-6) * step if worker and slow > spare else 0
        late += max(-gone / 10, min(gone / 10, want - late))
        if worker and recent:
            away = sum(t[2] for t in recent) / ticks
            speed = 1.0 if away <= 1.03 * tick else 0.95 * tick / away

        def place():
            return pos - 1 - late / tick + (lead / tick if step >= 0.95 * tick else 0)

        def needed():
            return min(place(), math.floor(pos - late / tick + 1e-9))

        def home(at):
            nonlocal out, newest
            newest += out[2]
            trips.append((at, out[3], at - out[0], out[2]))
            out = None

        def send(at):
            nonlocal out, sent
            due = math.floor(pos + 1e-9) - sent
            if due <= 0:
                return
            room = step if worker else max(1000 / 30 - work, work)
            count = min(due, max(1, int(room / max(typical, 1e-3))))
            taken.update({sent + 1 + n: vsync for n in range(count)})
            total = sum(cost(sent + 1 + n) for n in range(count))
            sent += count
            out = (at, at + total, count, total)

        if worker:
            if out and out[1] <= now:
                home(now)
            if not out:
                send(now)
            asked = out and (speed < 1 or needed() > newest + 1e-9 or math.floor(pos) > sent)
            if asked and out[0] + typical * out[2] - now <= spare:
                now = max(now, min(out[1], now + spare))
                if out[1] <= now:
                    home(now)
                    send(now)
        else:
            send(now)
            if out:
                now = out[1]
                home(now)
        pos -= max(0, needed() - newest)
        shown.append((vsync + lead, min(place(), newest)))
        busy = now + work
        vsync += step
        while busy > vsync + 0.01:
            vsync += step
            missed += 1
    tail = [s for s in shown if s[0] > seconds * 500]
    steps = [b[1] - a[1] for a, b in zip(tail, tail[1:])]
    full = {}
    for at, where in shown:
        for n in range(max(full, default=0) + 1, math.floor(where + 1e-6) + 1):
            full[n] = at
    waits = [full[n] - taken[n] for n in full if n in taken and full[n] > seconds * 500]
    return {
        "pictures": round(len(tail) / (seconds / 2)), "missed": missed,
        "speed": round((tail[-1][1] - tail[0][1]) * tick / (tail[-1][0] - tail[0][0]), 2),
        "step": [round(x, 2) for x in (min(steps), sum(steps) / len(steps), max(steps))],
        "late": round(late, 1), "answer": round(sum(waits) / len(waits), 1),
    }


if __name__ == "__main__":
    for hz in (120, 60):
        for ms in (1, 4, 8, 12, 15, 21, 40):
            print(f"worker, {hz} Hz, {ms} ms tick", run(lambda n, ms=ms: ms, hz))
    print("one tick of 300 ms among 1.5 ms", run(lambda n: 300 if n == 200 else 1.5, seconds=12))
    print("30 ms every tenth tick", run(lambda n: 30 if n % 10 == 0 else 2))
    for hz, work, ms in ((60, 5, 5), (60, 5, 12), (60, 5, 40), (30, 20, 5), (60, 25, 5)):
        print(f"Chrome, {hz} Hz, {work} ms picture, {ms} ms tick",
              run(lambda n, ms=ms: ms, hz, work=work, lead=0, worker=False))
