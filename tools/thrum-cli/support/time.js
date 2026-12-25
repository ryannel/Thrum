// The strip that holds the play of a running game: stop it, go to any tick it remembers, play on
// from there, and keep what was just played for somebody else to stand on.
const $ = id => document.getElementById(id);

/** Work the strip. `send` asks the game, `error` shows what went wrong. */
export function timeStrip({ send, error }) {
    let rate = 60, first = 0, latest = 0, at = 0, paused = false, live = false;
    let going = false, wanted = null, held = false;

    const seconds = ticks => `${(ticks / rate).toFixed(1)} s`;
    function draw() {
        $("time").hidden = !live;
        if (!live) return;
        $("time-pause").textContent = paused ? "Play" : "Pause";
        const strip = $("time-at"), shown = wanted ?? at;
        strip.min = first;
        strip.max = Math.max(latest, at);
        if (!held) strip.value = shown;
        const ahead = Math.max(0, latest - shown);
        $("time-tick").textContent = ahead
            ? `Tick ${shown} · ${seconds(ahead)} before the last`
            : `Tick ${shown} · remembers ${seconds(shown - first)}`;
        $("time-back").disabled = shown <= first;
        $("time-over").hidden = !(paused && ahead);
    }
    /** What the game says of itself, from its status. */
    function read(message) {
        const status = message?.result, recording = status?.recording;
        live = Boolean(recording) && !status.in_match;
        if (live && !going) {
            rate = status.tick_rate || rate;
            paused = status.paused;
            at = message.tick ?? at;
            first = recording.first_tick;
            latest = recording.latest_tick;
        }
        draw();
    }
    const status = () => send("status", {}, read);
    /** Go to the tick last asked for. A drag asks faster than a game can go. */
    function go(tick) {
        wanted = Math.min(Math.max(tick, first), Math.max(latest, at));
        draw();
        if (going) return;
        going = true;
        const asked = wanted;
        send("go", { tick: asked }, message => {
            going = false;
            if (message.result) {
                at = message.result.tick;
                paused = true;
                if (wanted !== asked) return go(wanted);
            }
            wanted = null;
            draw();
            status();
        });
    }
    $("time-pause").onclick = () => {
        if (paused) send("resume", {}, status);
        else send("pause", {}, status);
    };
    $("time-over").onclick = () => {
        send("take_over");
        send("resume", {}, status);
    };
    $("time-back").onclick = () => go((wanted ?? at) - 1);
    $("time-next").onclick = () => {
        const shown = wanted ?? at;
        if (shown < latest) return go(shown + 1);
        send("pause");
        send("step", { ticks: 1 }, status);
    };
    $("time-at").oninput = event => { held = true; go(Number(event.target.value)); };
    $("time-at").onchange = () => { held = false; draw(); };

    $("time-keep").onclick = async () => {
        const button = $("time-keep");
        button.disabled = true;
        $("time-kept").textContent = "Keeping it…";
        try {
            const reply = await fetch("/review/keep", { method: "POST", body: "{}" });
            const kept = await reply.json();
            if (!kept.marker) throw new Error(kept.message ?? kept.error ?? "Nothing was kept");
            $("time-kept").textContent = `${kept.says}. Paste this to your agent:`;
            $("time-marker").value = kept.marker;
            $("time-marker").hidden = $("time-copy").hidden = false;
        } catch (failure) {
            $("time-kept").textContent = "";
            error(failure.message);
        }
        button.disabled = false;
    };
    $("time-copy").onclick = async () => {
        $("time-marker").select();
        await navigator.clipboard.writeText($("time-marker").value);
        $("time-kept").textContent = "Copied. Paste it to your agent:";
    };
    return { read, gone: () => { live = going = held = false; wanted = null; draw(); } };
}
