// How far up from its root a blade so tall can stand before a piece of the level is in its way.
fn grass_under(root: vec3<f32>, tall: f32, piece: GrassPiece) -> f32 {
    let at = vec3(dot(piece.x, vec4(root, 1.0)), dot(piece.y, vec4(root, 1.0)), dot(piece.z, vec4(root, 1.0)));
    let up = vec3(piece.x.y, piece.y.y, piece.z.y);
    var first = 0.0;
    var last = tall;
    // Between its two ends each way, but for the ways in which it is round.
    let slow = select(up, vec3(1e-6), abs(up) < vec3(1e-6));
    let one = (-1.0 - at) / slow;
    let other = (1.0 - at) / slow;
    let ways = piece.round.xyz < vec3(0.5);
    let into = select(vec3(-1e9), min(one, other), ways);
    let out = select(vec3(1e9), max(one, other), ways);
    first = max(first, max(into.x, max(into.y, into.z)));
    last = min(last, min(out.x, min(out.y, out.z)));
    if any(!ways) {
        let round_at = at * piece.round.xyz;
        let round_up = up * piece.round.xyz;
        let a = max(dot(round_up, round_up), 1e-9);
        let b = dot(round_at, round_up);
        let within = b * b - a * (dot(round_at, round_at) - 1.0);
        if within <= 0.0 { return tall; }
        first = max(first, (-b - sqrt(within)) / a);
        last = min(last, (-b + sqrt(within)) / a);
    }
    return select(tall, first, first < last);
}
