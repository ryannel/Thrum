    for (var band = 0u; band < 3u; band++) {
        if settings.heights[band + 1u] > 0.0 {
            let carried = cascade_wave(point, carriage.motion, band, carriage.gradient);
            let wave = carried.wave;
            bands[band] = carried;
            out.advection_rate[band] = carried.advection_rate;
            out.cascades[band] = CascadeSample(
                wave.displacement.y,
                array(wave.slope.x, wave.slope.y),
                array(carried.differential.x, carried.differential.y, carried.differential.z, carried.differential.w),
                array(wave.velocity.x, wave.velocity.y, wave.velocity.z),
            );
        }
    }
