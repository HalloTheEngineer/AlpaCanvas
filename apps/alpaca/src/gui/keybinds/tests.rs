use super::*;

#[test]
fn parses_and_formats_bindings() {
    let binding = Binding::parse("Ctrl+Shift+D").expect("binding");
    assert_eq!(binding.display(), "Ctrl+Shift+D");
    assert_eq!(Binding::parse("F5").unwrap().display(), "F5");
    assert_eq!(Binding::parse("/").unwrap().display(), "/");
    assert_eq!(Binding::parse("ctrl+,").unwrap().display(), "Ctrl+,");
    assert_eq!(Binding::parse("Ctrl+Escape").unwrap().display(), "Ctrl+Esc");
    assert!(Binding::parse("").is_none());
    assert!(Binding::parse("Ctrl+").is_none());
    assert!(Binding::parse("Hyper+F").is_none());
}

#[test]
fn defaults_parse_and_round_trip() {
    let keybinds = Keybinds::default();
    for action in ALL_ACTIONS {
        assert!(
            !keybinds.get(*action).is_empty(),
            "{} has no default",
            action.id()
        );
    }
    let map = keybinds.to_map();
    assert_eq!(Keybinds::from_map(&map), keybinds);
}

#[test]
fn rejects_conflicting_bindings_within_a_context() {
    let mut keybinds = Keybinds::default();
    let binding = Binding::parse("F").unwrap();
    assert_eq!(
        keybinds.set_binding(Action::Alerts, binding),
        Err(BindingError::Conflict(Action::FitChart))
    );
}

#[test]
fn allows_chart_and_equity_shortcuts_to_share_a_key() {
    let mut keybinds = Keybinds::default();
    assert!(keybinds
        .set_binding(Action::EquityAll, Binding::parse("6").unwrap())
        .is_ok());
    assert!(keybinds
        .set_binding(Action::TimeframeDay1, Binding::parse("6").unwrap())
        .is_ok());
}

#[test]
fn reset_restores_defaults() {
    let mut keybinds = Keybinds::default();
    keybinds
        .set_binding(Action::FitChart, Binding::parse("Ctrl+G").unwrap())
        .unwrap();
    assert_eq!(keybinds.display(Action::FitChart), "Ctrl+G");
    keybinds.reset(Action::FitChart);
    assert_eq!(keybinds.display(Action::FitChart), "F");
    keybinds.reset_all();
    assert_eq!(keybinds, Keybinds::default());
}

#[test]
fn tab_shortcuts_stay_available_while_typing() {
    let keybinds = Keybinds::default();
    let tab = Key::from_name("Tab").expect("tab key");
    assert_eq!(
        resolve(
            &keybinds,
            tab,
            ModifierType::CONTROL_MASK,
            true,
            ChartView::Chart
        ),
        Some(Action::NextTab)
    );
    assert_eq!(
        resolve(
            &keybinds,
            tab,
            ModifierType::CONTROL_MASK | ModifierType::SHIFT_MASK,
            true,
            ChartView::Chart
        ),
        Some(Action::PreviousTab)
    );
    assert_eq!(
        resolve(
            &keybinds,
            Key::ISO_Left_Tab,
            ModifierType::CONTROL_MASK | ModifierType::SHIFT_MASK,
            true,
            ChartView::Chart
        ),
        Some(Action::PreviousTab)
    );
    let t = Key::from_name("t").expect("t key");
    assert_eq!(
        resolve(
            &keybinds,
            t,
            ModifierType::CONTROL_MASK,
            true,
            ChartView::Chart
        ),
        Some(Action::NewTab)
    );
    assert_eq!(
        resolve(
            &keybinds,
            t,
            ModifierType::CONTROL_MASK | ModifierType::SHIFT_MASK,
            true,
            ChartView::Chart
        ),
        Some(Action::ReopenTab)
    );
    let w = Key::from_name("w").expect("w key");
    assert_eq!(
        resolve(
            &keybinds,
            w,
            ModifierType::CONTROL_MASK,
            true,
            ChartView::Chart
        ),
        Some(Action::CloseTab)
    );
}

#[test]
fn resolves_only_available_contexts() {
    let keybinds = Keybinds::default();
    let key = Key::from_name("f").unwrap();
    assert_eq!(
        resolve(
            &keybinds,
            key,
            ModifierType::empty(),
            false,
            ChartView::Chart
        ),
        Some(Action::FitChart)
    );
    assert_eq!(
        resolve(
            &keybinds,
            key,
            ModifierType::empty(),
            true,
            ChartView::Chart
        ),
        None
    );
}

#[test]
fn adds_replaces_and_removes_secondary_bindings() {
    let mut keybinds = Keybinds::default();
    assert_eq!(keybinds.display(Action::Search), "Ctrl+F, /");
    keybinds
        .add_binding(Action::Search, Binding::parse("Ctrl+K").unwrap())
        .unwrap();
    assert_eq!(keybinds.display(Action::Search), "Ctrl+F, /, Ctrl+K");
    assert_eq!(
        keybinds.add_binding(Action::Search, Binding::parse("Ctrl+F").unwrap()),
        Ok(())
    );
    assert_eq!(keybinds.get(Action::Search).len(), 3);

    keybinds
        .replace_binding_at(Action::Search, 1, Binding::parse("Ctrl+Shift+F").unwrap())
        .unwrap();
    assert_eq!(
        keybinds.display(Action::Search),
        "Ctrl+F, Ctrl+Shift+F, Ctrl+K"
    );
    assert_eq!(
        keybinds.remove_binding_at(Action::Search, 2),
        Some(Binding::parse("Ctrl+K").unwrap())
    );
    assert_eq!(keybinds.display(Action::Search), "Ctrl+F, Ctrl+Shift+F");
    assert_eq!(keybinds.remove_binding_at(Action::Search, 9), None);
}

#[test]
fn limits_and_rejects_conflicting_bindings() {
    let mut keybinds = Keybinds::default();
    keybinds
        .add_binding(Action::Search, Binding::parse("Ctrl+K").unwrap())
        .unwrap();
    assert_eq!(
        keybinds.add_binding(Action::Search, Binding::parse("Ctrl+L").unwrap()),
        Err(BindingError::Limit)
    );
    assert_eq!(
        keybinds.add_binding(Action::Alerts, Binding::parse("Ctrl+R").unwrap()),
        Err(BindingError::Conflict(Action::Refresh))
    );
    assert_eq!(
        keybinds.replace_binding_at(Action::Search, 0, Binding::parse("Ctrl+R").unwrap()),
        Err(BindingError::Conflict(Action::Refresh))
    );
    assert_eq!(
        keybinds.replace_binding_at(Action::Search, 9, Binding::parse("Ctrl+K").unwrap()),
        Err(BindingError::Missing)
    );
}

#[test]
fn replay_defaults_resolve_only_in_chart_context() {
    let keybinds = Keybinds::default();
    assert_eq!(keybinds.display(Action::ReplayToggle), "Space");
    assert_eq!(keybinds.display(Action::ReplayBackward), "Left");
    assert_eq!(keybinds.display(Action::ReplayForward), "Right");
    let left = Key::from_name("Left").expect("left key");
    assert_eq!(
        resolve(
            &keybinds,
            left,
            ModifierType::empty(),
            false,
            ChartView::Chart,
        ),
        Some(Action::ReplayBackward)
    );
    assert_eq!(
        resolve(
            &keybinds,
            left,
            ModifierType::empty(),
            false,
            ChartView::Equity,
        ),
        None
    );
}

#[test]
fn pane_and_watchlist_defaults_resolve() {
    let keybinds = Keybinds::default();
    assert_eq!(keybinds.display(Action::PaneToggleTable), "Ctrl+Shift+P");
    assert_eq!(
        keybinds.display(Action::PaneToggleWatchlist),
        "Ctrl+Shift+W"
    );
    assert_eq!(keybinds.display(Action::WatchlistDeleteSymbol), "Delete");
    assert!(keybinds.matches(
        Action::WatchlistDeleteSymbol,
        Key::Delete,
        ModifierType::empty()
    ));
}
