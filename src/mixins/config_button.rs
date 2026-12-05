fn config_button(game: &mut Game<'_>) {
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
