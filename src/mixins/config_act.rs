fn config_act(game: &mut Game<'_>, events: &Vec<Event>) -> ::core::ops::ControlFlow<Result<()>> {
    let _ = (game, events);
    ::core::ops::ControlFlow::Break(Ok(()))
}
