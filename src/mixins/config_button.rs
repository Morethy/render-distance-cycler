fn config_button(game: &mut Game<'_>) {
    if render_distance_cycler::take_config_request() {
        match mod_api::__private::create_config_screen(&*game, "render_distance_cycler") {
            Some(Ok(true)) => {
                game.native_mod_screen_parent =
                    mod_api::prelude::ScreensClientHost::mod_screen_open(
                        game,
                        "render_distance_cycler",
                    );
            }
            Some(Err(reason)) => log::error!("render_distance_cycler: {reason}"),
            Some(Ok(false)) | None => {}
        }
        return;
    }
    if game.ui.options.stack.last() != Some(&sunrise_client::options_ui::Page::NativeGame) {
        return;
    }
    let Some(page) = game.settings.mods.native_game.as_mut() else {
        return;
    };
    let act = sunrise_client::mod_list::NativeGameAct::BuildServer;
    if page
        .buttons
        .iter()
        .any(|(label, existing)| label.as_str() == "Config" && *existing == act)
    {
        return;
    }
    page.buttons.push(("Config".to_owned(), act));
}
