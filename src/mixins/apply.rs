fn apply(game: &mut Game<'_>) {
    if game.is_logical_server() {
        return;
    }
    let Some(target) = render_distance_cycler::take_pending() else {
        return;
    };
    let max = sunrise_client::options_file::MAX_RENDER_DISTANCE;
    let applied = target.clamp(2, max);
    game.settings.render_distance = applied;
    game.apply_settings();
    render_distance_cycler::report_applied(applied);
}
