//! The values a picture's sprite shader reads from this screen.

/// The values this screen set for its scene's sprite shader, as the renderer takes them, in the
/// recycled vector. A scene with no shader takes none.
pub(super) fn fill(
    game: &crate::TestGame,
    recycled: &mut Vec<thrum_render::sprite::SpriteShaderValue<'static>>,
) -> Vec<thrum_render::sprite::SpriteShaderValue<'static>> {
    let mut values = std::mem::take(recycled);
    let Some(shader) = game.views[game.authority.state.scene].shader else {
        return values;
    };
    game.screen.with_value::<crate::ShaderInputs, _>(|inputs| {
        values.extend(
            inputs
                .into_iter()
                .flat_map(|inputs| inputs.of(shader.0))
                .map(|entry| thrum_render::sprite::SpriteShaderValue {
                    name: entry.field,
                    components: entry.components,
                    value: entry.value,
                }),
        );
    });
    values
}
