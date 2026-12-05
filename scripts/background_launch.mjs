// LaunchServices applications do not reliably inherit the invoking shell's environment.
export function openBackground(bundle, ...args) {
    const settings = {THRUM_BACKGROUND: process.env.THRUM_BACKGROUND ?? "1"};
    if (process.env.THRUM_DISPLAY !== undefined) settings.THRUM_DISPLAY = process.env.THRUM_DISPLAY;
    return ["-g", "-n", "-W",
        ...Object.entries(settings).flatMap(([key, value]) => ["--env", `${key}=${value}`]),
        bundle, "--args", ...args];
}
