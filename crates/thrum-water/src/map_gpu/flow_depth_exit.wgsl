            let tolerance = max(select(0.000002, 0.00025, has_chop), settled);
            if error <= tolerance { work.reason=select(1u,2u,has_chop); break; }
            // On a single deep, unjoined sheet, two owned trials of
            // opposite sign enclose a crossing. Keep the existing best
            // hit only if it is one endpoint. A small residual alone can
            // leave a metre of uncertainty near the horizon.
            if play && play_crossing(i, best_step, residual, previous_residual) {
                let span = height - previous_height;
                let travel = span * direction;
                let delta = solve_horizontal(x.xz, y.xz, travel, mesh_det);
                if play_span(span, delta) {
                    let before = input.world.xz + fma(direction,vec2(previous_height),origin);
                    let spacing_bed = map.origin_spacing_margin.z;
                    let here = (column-map.origin_spacing_margin.xy)/spacing_bed;
                    let there = (before-map.origin_spacing_margin.xy)/spacing_bed;
                    if play_cell(here, there) {
                        let c = map_cell(column);
                        if play_sheet(c.inside, c.candidates, river_id, c.heights, sample.level, sample.swash) {
                            work.crossing = true;
                            work.reason = 3u;
                            break;
                        }
                    }
                }
            }
