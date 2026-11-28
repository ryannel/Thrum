    // Use the same world-space pattern on both sides of the receiving mouth.
    if ((fall_receiver_mask >> row.body) & 1u) != 0u {
        lace = river_foam_cover(stocks, point.xz, row.current, vec4(0.0), footprint);
    } else
