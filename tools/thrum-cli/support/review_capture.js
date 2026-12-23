// Play a turn on this page's clock and keep every frame the engine submits, for `thrum takes`.
// The page's own frame loop is held, so the first frame here is the turn's first.
window.thrumTake = (() => {
    const kept = [];
    const crcs = Uint32Array.from({ length: 256 }, (_, byte) => {
        for (let bit = 0; bit < 8; bit++) byte = byte & 1 ? byte >>> 1 ^ 0xedb88320 : byte >>> 1;
        return byte;
    });
    function chunk(type, data) {
        const out = new Uint8Array(data.length + 12), view = new DataView(out.buffer);
        view.setUint32(0, data.length);
        for (let at = 0; at < 4; at++) out[4 + at] = type.charCodeAt(at);
        out.set(data, 8);
        let crc = ~0;
        for (let at = 4; at < out.length - 4; at++) crc = crc >>> 8 ^ crcs[(crc ^ out[at]) & 255];
        view.setUint32(out.length - 4, ~crc);
        return out;
    }
    // A canvas would change the colour under transparent pixels, so write the PNG directly.
    async function png(pixels, width, height) {
        const rows = new Uint8Array((width * 4 + 1) * height);
        for (let y = 0; y < height; y++) {
            rows.set(pixels.subarray(y * width * 4, (y + 1) * width * 4), y * (width * 4 + 1) + 1);
        }
        const packed = await new Response(
            new Blob([rows]).stream().pipeThrough(new CompressionStream("deflate"))).arrayBuffer();
        const head = new Uint8Array(13), view = new DataView(head.buffer);
        view.setUint32(0, width);
        view.setUint32(4, height);
        head.set([8, 6], 8);
        return new Blob([
            Uint8Array.of(137, 80, 78, 71, 13, 10, 26, 10),
            chunk("IHDR", head), chunk("IDAT", new Uint8Array(packed)), chunk("IEND", new Uint8Array()),
        ]);
    }
    async function capture({ frames, durationMs, settings }) {
        const game = window.thrum;
        const nextFrame = () => new Promise(requestAnimationFrame);
        let now = await nextFrame();
        for (const [key, value] of settings) game.edit_control(key, value, now);
        const start = now, submitted = [], images = [], writing = [];
        let chances = 0;
        const drain = () => {
            for (let image = game.poll(); image; image = game.poll()) {
                const { pixels, ...record } = image;
                images.push(record);
                writing.push(png(pixels, record.width, record.height));
            }
        };
        game.capture();
        try {
            while (submitted.length < frames && now - start <= durationMs) {
                if (window.thrumError) throw window.thrumError;
                window.thrumManualTime = now;
                chances++;
                if (game.frame(now)) {
                    submitted.push({ at: now, world: JSON.parse(game.witness()) });
                }
                drain();
                now = await nextFrame();
            }
            const until = performance.now() + 8000;
            while (images.length < submitted.length && performance.now() < until) {
                drain();
                await new Promise(done => setTimeout(done, 4));
            }
        } finally {
            game.endCapture();
        }
        // Submissions are numbered in order, so a picture the tap lost leaves a gap here.
        const first = images[0]?.submission;
        const pictures = images.map(image => {
            const frame = submitted[image.submission - first];
            if (frame?.world.commit_tick !== image.tick) {
                throw new Error(`submission ${image.submission} drew tick ${image.tick}, not its frame's`);
            }
            const { timeline, view } = frame.world;
            return { ...image, at: frame.at, world: { timeline, view } };
        });
        kept.splice(0, kept.length, ...await Promise.all(writing));
        window.thrumManual = false;
        return { chances, pictures };
    }
    return {
        capture,
        png: async nth => {
            const url = await new Promise((done, failed) => {
                const reader = new FileReader();
                reader.onload = () => done(reader.result);
                reader.onerror = () => failed(reader.error);
                reader.readAsDataURL(kept[nth]);
            });
            return url.slice(url.indexOf(",") + 1);
        },
    };
})();
undefined;
