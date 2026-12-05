fn config_act(game: &mut Game<'_>, events: &Vec<Event>) -> ::core::ops::ControlFlow<Result<()>> {
    if !events.iter().any(|event| {
        matches!(
            event,
            Event::NativeGame(sunrise_client::mod_list::NativeGameAct::BuildServer)
        )
    }) {
        return ::core::ops::ControlFlow::Continue(Ok(()));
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
    ::core::ops::ControlFlow::Break(Ok(()))
}
