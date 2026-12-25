// What a view beside the picture shows of a wood: its cards.

@fragment fn wood_card_fragment(input: WoodCard) -> SecondaryOpaqueOutput {
    if wood_leaves_out(input.position.xy, unpack2x16unorm(input.more.x)) { discard; }
    let seen = wood_seen(input);
    if seen.cover < wood_cut(input.position.xy, seen.level) { discard; }
    let plain = wood_card_plain(input, seen);
    if outside_secondary_clip(plain) { discard; }
    return secondary_fragment_output(
        wood_card_shade(input, plain, seen, unshadowed_receiver(plain), false));
}

@fragment fn wood_card_shadowed_fragment(input: WoodCard) -> SecondaryOpaqueOutput {
    if wood_leaves_out(input.position.xy, unpack2x16unorm(input.more.x)) { discard; }
    let seen = wood_seen(input);
    if seen.cover < wood_cut(input.position.xy, seen.level) { discard; }
    let plain = wood_card_plain(input, seen);
    if outside_secondary_clip(plain) { discard; }
    return secondary_fragment_output(
        wood_card_shade(input, plain, seen, forward_shadow_receiver(plain), true));
}
