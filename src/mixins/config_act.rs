fn config_act(events: Vec<Event>) -> Vec<Event> {
    let mut requested = false;
    let events = events
        .into_iter()
        .filter(|event| {
            let hit = matches!(
                event,
                Event::NativeGame(sunrise_client::mod_list::NativeGameAct::BuildServer)
            );
            requested |= hit;
            !hit
        })
        .collect();
    if requested {
        render_distance_cycler::request_config();
    }
    events
}
