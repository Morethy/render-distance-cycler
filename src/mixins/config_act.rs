fn config_act(game: &mut Game<'_>, events: &Vec<Event>) -> ::core::ops::ControlFlow<Result<()>> {
    let _ = game;
    if !events.iter().any(|event| {
        matches!(
            event,
            Event::NativeGame(sunrise_client::mod_list::NativeGameAct::BuildServer)
        )
    }) {
        return ::core::ops::ControlFlow::Continue(Ok(()));
    }
    ::core::ops::ControlFlow::Break(Ok(()))
}
