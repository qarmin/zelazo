use super::*;

fn ended((outcome, _): (Option<SnackbarOutcome>, Task<SnackbarInput>)) -> Option<SnackEnd> {
    outcome.map(|outcome| outcome.end)
}

#[test]
fn snacks_wait_their_turn_and_a_stale_timer_ends_nothing() {
    let mut bar = Snackbars::new("snacks");
    let (first, _) = bar.show(Snack::new("Saved"));
    let (second, _) = bar.show(Snack::new("Deleted").action("Undo"));
    assert_eq!((bar.shown().map(|(id, _)| id), bar.waiting()), (Some(first), 1));
    assert_eq!(
        ended(bar.apply(SnackbarInput::Expired(second))),
        None,
        "not the shown one"
    );
    assert_eq!(
        ended(bar.apply(SnackbarInput::Expired(first))),
        Some(SnackEnd::TimedOut)
    );
    assert_eq!(
        bar.shown().map(|(id, snack)| (id, snack.text.as_str())),
        Some((second, "Deleted"))
    );
    assert_eq!(
        ended(bar.apply(SnackbarInput::Expired(first))),
        None,
        "the first one's timer again"
    );
    let outcome = bar.apply(SnackbarInput::Action(second)).0;
    assert_eq!(
        outcome,
        Some(SnackbarOutcome {
            id: second,
            end: SnackEnd::Action
        })
    );
    assert!(bar.shown().is_none());
    assert_eq!(ended(bar.dismiss()), None);
}

#[test]
fn a_drag_past_a_third_of_the_width_swipes_the_snack_away_and_a_shorter_one_puts_it_back() {
    let mut bar = Snackbars::new("snacks");
    bar.show(Snack::new("Saved"));
    bar.apply(SnackbarInput::Dragged(40.0));
    assert_eq!(ended(bar.apply(SnackbarInput::Released { width: 300.0 })), None);
    assert!(bar.dragged.abs() < f32::EPSILON, "back in place");
    bar.apply(SnackbarInput::Dragged(-60.0));
    bar.apply(SnackbarInput::Dragged(-60.0));
    assert_eq!(
        ended(bar.apply(SnackbarInput::Released { width: 300.0 })),
        Some(SnackEnd::Swiped)
    );
}

#[test]
fn clear_drops_the_waiting_snacks_too() {
    let mut bar = Snackbars::new("snacks");
    bar.show(Snack::new("a"));
    bar.show(Snack::new("b"));
    bar.clear();
    assert!(bar.shown().is_none());
    assert_eq!(bar.waiting(), 0);
}

#[test]
fn the_snack_is_a_named_status_with_its_action_and_close_button() {
    let cx = ViewCx::default();
    let mut bar = Snackbars::new("snacks");
    assert!(snackbar(&cx, &bar, |input| input).is_none());
    bar.show(
        Snack::new("Deleted")
            .action("Undo")
            .closable()
            .time(SnackbarTime::UntilDismissed),
    );
    let built = snackbar(&cx, &bar, |input| input).expect("a snack").build();
    assert!(built.diagnostics.is_empty(), "{:?}", built.diagnostics);
    assert_eq!(built.node.layer, Layer::Tooltip);
    let card = built.node.find(&NodeKey::new("snacks-snack")).expect("the snack");
    assert_eq!((card.role, card.name.clone()), (Role::Status, Some("Deleted".into())));
    let children: Vec<&str> = card.children.iter().map(|child| child.key.as_str()).collect();
    assert_eq!(children, ["snacks-text", "snacks-action", "snacks-close"]);
}
