// The page supplies a clock, controls persistence, and records Rust's observations.
import initialize, { SocketPlayer } from './match_proof.js';

await initialize();
const config = await (await fetch('/config')).json();
const { bodies, trace, rule_set } = config;
const address = new URL(location.href);
const code = address.hash.slice(1);
const service = address.searchParams.get('service');
const tokenKey = service && code ? `player token ${service} ${code}` : 'player token';
const pause = () => new Promise(resolve => setTimeout(resolve, 25));
const control = async (rows = []) => (await fetch('/rows', {
    method: 'POST', body: JSON.stringify(rows),
})).text();
while ((await control()) === 'hold') await pause();
let ticket = config.ticket;
if (service && code) {
    for (;;) {
        let record;
        try {
            const answer = await fetch(new URL('/resolve', service), {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ code, rule_set }),
            });
            const payload = await answer.json();
            ticket = answer.ok ? payload.ticket : undefined;
            record = ticket ? { outcome: 'ticket', ticket } : { outcome: 'refused', reason: payload.reason };
        } catch {
            // A refused preflight or a response without CORS permission is
            // indistinguishable from a network failure to this page.
            record = { outcome: 'no readable answer' };
        }
        let next = await control([{ event: 'resolve', ...record, wall_us: Date.now() * 1000 }]);
        if (ticket) break;
        while (next !== 'retry') {
            await pause();
            next = await control();
        }
    }
}
let saved = sessionStorage.getItem(tokenKey) ?? '';
let player = new SocketPlayer(ticket, bodies, saved, trace);
let nextRecord = 0;
let command = '';
let pending = [];
let uploading = false;
const nextTurn = new MessageChannel();
nextTurn.port1.onmessage = () => poll().catch(report);

async function poll() {
    const before = player.tick();
    pending.push(...JSON.parse(player.advance()));
    const token = player.token();
    if (token && token !== saved) {
        sessionStorage.setItem(tokenKey, token);
        saved = token;
    }
    if (!uploading && performance.now() >= nextRecord) {
        nextRecord = performance.now() + 75;
        uploading = true;
        const batch = pending;
        pending = [];
        upload(batch).catch(report).finally(() => { uploading = false; });
    }
    // Yield between steps without adding a nested timer delay to catch-up.
    if (player.tick() > before) nextTurn.port2.postMessage(null);
    else setTimeout(() => poll().catch(report), 1);
}

async function upload(batch) {
    const response = await fetch('/rows', { method: 'POST', body: JSON.stringify(batch) });
    if (!response.ok) throw new Error(await response.text());
    const next = await response.text();
    if (next !== command) {
        if (next === 'reconnect') {
            player.free();
            player = new SocketPlayer(ticket, bodies, saved, trace);
        }
        if (next === 'perturb') pending.push(JSON.parse(player.perturb()));
        command = next;
    }
}

function report(error) {
    return fetch('/rows', { method: 'POST', body: JSON.stringify([{ event: 'error', reason: String(error) }]) });
}

await poll().catch(report);
