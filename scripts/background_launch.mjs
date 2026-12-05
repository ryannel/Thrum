// LaunchServices applications do not reliably inherit the invoking shell's environment.
export function openBackground(bundle, ...args) {
    const settings = {THRUM_BACKGROUND: process.env.THRUM_BACKGROUND ?? "1"};
    for (const key of ["THRUM_DISPLAY", "THRUM_VIRTUAL_DISPLAY_ID"]) {
        if (process.env[key] !== undefined) settings[key] = process.env[key];
    }
    return ["-g", "-n", "-W",
        ...Object.entries(settings).flatMap(([key, value]) => ["--env", `${key}=${value}`]),
        bundle, "--args", ...args];
}
