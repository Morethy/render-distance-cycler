fn config_button(value: Option<NativeGame>) -> Option<NativeGame> {
    let mut game = value?;
    game.buttons.push(("Config".to_owned(), NativeGameAct::BuildServer));
    Some(game)
}
