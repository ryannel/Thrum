            let shift = fma(direction, vec2(height), origin);
            if !river_trial_in_bounds(height, water.heights.x, below, shift, spacing) {
                // Bypass an ill-conditioned origin. On later steps the
                // height cap leaves the best owned intersection in place.
                work.reason = select(0u, 5u, i > 0u);
                break;
            }
            let screen = solve_horizontal(x.xz, y.xz, shift, mesh_det);
            let rest = input.rest + screen.x * rest_x + screen.y * rest_y;
            let column = input.world.xz + shift;
            let point = river_ownership_point(column, rest, transformed);
            let raster = input.world.y + dot(mesh_gradient, screen);
            let datum = mesh_level + dot(mesh_gradient - retained_gradient, screen);
            let moved = shift - held_at;
            let reach = select(river_reach(held), 0.0, below || transformed);
            if any(point != held_point) && dot(moved, moved) >= reach * reach {
                held = surface_pixel(point, input.body);
                held_at = shift;
                held_point = point;
                held_datum = datum;
                work.probes+=1u;
            } else {
                work.reused+=1u;
            }
            var sample = held;
            sample.level += datum - held_datum;
            sample.previous_level += datum - held_datum;
            if !sample.owned { work.reason=4u; break; }
            work.steps=i+1u;
            let sheet = river_sheet_height(column, spacing, sample, raster, datum, transformed,
                river_refinement(column, surface_body(input.body), spacing), settled);
            let residual = (sheet - input.world.y) - height;
            let error = abs(residual);
            // Keep the best owned intersection if the iteration crosses a
            // crease or runs out of steps on a grazing ray.
            if error < best_error {
                best_error = error;
                best_step = i;
                surface.rest = rest;
                surface.world = input.world + vec3(shift.x, height, shift.y);
                row = sample;
                let corrected = fma(m[2].zw, vec2(shift.y),
                    fma(m[1].zw, vec2(height), fma(m[0].zw, vec2(shift.x), clip.zw)));
                depth = clamp(corrected.x / corrected.y, 0.0, 1.0);
            }
