fn config_act(game: &mut Game<'_>, events: &mut Vec<Event>) {
    let mut clicked = false;
    events.retain(|event| {
        if matches!(
            event,
            Event::NativeGame(sunrise_client::mod_list::NativeGameAct::BuildServer)
        ) {
            clicked = true;
            false
        } else {
            true
        }
    });
    if !clicked {
        return;
    }
    match mod_api::__private::create_config_screen(&*game, "render_distance_cycler") {
        Some(Ok(true)) => {
            game.native_mod_screen_parent = mod_api::prelude::ScreensClientHost::mod_screen_open(
                game,
                "render_distance_cycler",
            );
        }
        Some(Err(reason)) => log::error!("render_distance_cycler: {reason}"),
        Some(Ok(false)) | None => {}
    }
}
