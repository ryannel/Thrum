import {spawnSync} from "node:child_process";
import {fileURLToPath} from "node:url";

function readSitting(env) {
    const reader = fileURLToPath(new URL("./panel_access.py", import.meta.url));
    return spawnSync("/usr/bin/python3", ["-E", "-s", reader], {env}).status === 0;
}

export function panelDecision(env = process.env, live = readSitting) {
    if (!["build", "review", "plan"].includes(env.ORCHESTRATE_ROLE)) return;
    if (env.THRUM_BACKGROUND !== "0" && env.THRUM_REQUIRE_BUILTIN_DISPLAY !== "1") return;
    if (!live(env)) {
        throw new Error("An attended window needs a live panel sitting. Use scripts/background_launch.py for a leased window or an off-screen route (MCP offscreen or thrum shot). For the built-in panel, end BLOCKED needs_access and name the sitting the lead or owner needs to grant with scripts/panel_sitting.py.");
    }
}

// LaunchServices applications do not reliably inherit the invoking shell's environment.
export function openBackground(bundle, ...args) {
    panelDecision();
    const settings = {THRUM_BACKGROUND: process.env.THRUM_BACKGROUND ?? "1"};
    for (const key of ["THRUM_DISPLAY", "THRUM_VIRTUAL_DISPLAY_ID", "THRUM_REQUIRE_BUILTIN_DISPLAY",
                       "ORCHESTRATE_ROLE", "THRUM_PANEL_SITTING"]) {
        if (process.env[key] !== undefined) settings[key] = process.env[key];
    }
    return ["-g", "-n", "-W",
        ...Object.entries(settings).flatMap(([key, value]) => ["--env", `${key}=${value}`]),
        bundle, "--args", ...args];
}
