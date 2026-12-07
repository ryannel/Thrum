export const walkMs = 12_000;
export const captureIntervalMs = 32;

export function captureLimits(mode, frameBytes) {
  // At most one submission per capture interval before the endpoint, then one
  // at or after it. Slow frames skip opportunities rather than adding any.
  const record_limit = mode === 'realtime'
    ? Math.ceil(walkMs / captureIntervalMs) + 1
    : mode === 'fixed' ? 2 : 0;
  // Budget against zlib's conservative deflateBound plus the gzip wrapper,
  // not the average compression ratio of a particular Sun or binding.
  const gzipBound = frameBytes + Math.floor(frameBytes / 8) +
    Math.floor(frameBytes / 64) + 64;
  return {record_limit, output_allowance: record_limit * gzipBound};
}
