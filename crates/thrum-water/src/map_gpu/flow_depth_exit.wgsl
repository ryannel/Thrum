            let tolerance = select(0.000002, 0.00025, has_chop);
            if error <= tolerance { break; }
            // On a single deep, unjoined sheet, two owned trials of
            // opposite sign enclose a crossing. Keep the existing best
            // hit only if it is one endpoint. A small residual alone can
            // leave a metre of uncertainty near the horizon.
            if play && i > 0u && best_step + 1u >= i &&
                (residual < 0.0) != (previous_residual < 0.0) {
                let span = height - previous_height;
                let travel = span * direction;
                let delta = solve_horizontal(x.xz, y.xz, travel, mesh_det);
                if abs(span) <= 0.005 && dot(delta,delta) <= 0.5625 {
                    let before = input.world.xz + fma(direction,vec2(previous_height),origin);
                    let spacing_bed = map.origin_spacing_margin.z;
                    let here = (column-map.origin_spacing_margin.xy)/spacing_bed;
                    let there = (before-map.origin_spacing_margin.xy)/spacing_bed;
                    if all(floor(here) == floor(there)) {
                        let c = map_cell(column);
                        let depth_guard=max(0.125, 2.0 * sample.swash);
                        if c.inside && c.candidates == (1u << river_id) &&
                            all(c.heights < vec4(sample.level - depth_guard)) &&
                            all(fract(here)>vec2(0.0)) && all(fract(there)>vec2(0.0)) {
                            break;
                        }
                    }
                }
            }
