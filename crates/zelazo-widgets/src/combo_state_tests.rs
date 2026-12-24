use super::*;

fn fruit() -> ComboOptions {
    ComboOptions::new(["Pineapple", "Red apple", "Apple", "Pear", "Łódź plum"])
}

fn labels<'a>(options: &'a ComboOptions, text: &str) -> Vec<&'a str> {
    options
        .matching(text)
        .into_iter()
        .map(|index| options.labels()[index].as_str())
        .collect()
}

fn typed(state: &mut ComboState, text: &str, options: &ComboOptions) {
    assert_eq!(
        state.apply(ComboInput::Text(text.into()), options),
        Some(ComboOutcome::Typed)
    );
}

#[test]
fn the_best_matches_come_first_in_any_case() {
    let options = fruit();
    assert_eq!(labels(&options, "APP"), ["Apple", "Red apple", "Pineapple"]);
    assert_eq!(labels(&options, "łó"), ["Łódź plum"]);
    assert_eq!(labels(&options, "  ").len(), 5, "nothing typed matches everything");
    assert_eq!(labels(&options, "kiwi"), [""; 0]);
    assert_eq!(
        labels(&options.clone().filter(ComboFilter::Prefix), "p"),
        ["Pineapple", "Pear"]
    );
    assert_eq!(labels(&options.filter(ComboFilter::Given), "kiwi").len(), 5);
}

#[test]
fn a_word_that_starts_with_the_text_counts_even_after_a_match_inside_another() {
    let options = ComboOptions::new(["Unsnappy", "Snappy apps"]);
    assert_eq!(labels(&options, "app"), ["Snappy apps", "Unsnappy"]);
}

#[test]
fn free_text_stays_and_the_list_only_suggests() {
    let options = fruit();
    let mut state = ComboState::default();
    typed(&mut state, "app", &options);
    assert_eq!((state.is_open(), state.marked(&options)), (true, None));
    assert_eq!(state.apply(ComboInput::Enter, &options), Some(ComboOutcome::Entered));
    assert_eq!((state.text(), state.is_open()), ("app", false));

    typed(&mut state, "app", &options);
    state.apply(ComboInput::Move(ComboMove::Next), &options);
    state.apply(ComboInput::Move(ComboMove::Next), &options);
    assert_eq!(state.marked(&options), Some(1));
    assert_eq!(state.apply(ComboInput::Enter, &options), Some(ComboOutcome::Picked(1)));
    assert_eq!((state.text(), state.is_open()), ("Red apple", false));

    typed(&mut state, "my own", &options);
    assert_eq!(state.apply(ComboInput::Leave, &options), None);
    assert_eq!((state.text(), state.is_open()), ("my own", false));
}

#[test]
fn with_only_options_the_best_match_is_marked_and_other_text_gives_way() {
    let options = fruit().only_options();
    let mut state = ComboState::new("Pear");
    typed(&mut state, "app", &options);
    assert_eq!(state.marked(&options), Some(2));
    assert_eq!(state.picked(), Some("Pear"), "typing picks nothing yet");
    assert_eq!(state.apply(ComboInput::Leave, &options), Some(ComboOutcome::Picked(2)));
    assert_eq!((state.text(), state.picked()), ("Apple", Some("Apple")));

    typed(&mut state, "kiwi", &options);
    assert_eq!(state.apply(ComboInput::Enter, &options), None);
    assert_eq!(state.text(), "Apple");

    typed(&mut state, "pear", &options);
    state.apply(ComboInput::Close, &options);
    assert_eq!(
        state.apply(ComboInput::Leave, &options),
        Some(ComboOutcome::Picked(3)),
        "an option typed whole counts though the list was closed"
    );

    typed(&mut state, "pe", &options);
    state.apply(ComboInput::Close, &options);
    assert_eq!(state.text(), "pe", "closing the list keeps the text");
    assert_eq!(state.apply(ComboInput::Leave, &options), None);
    assert_eq!(state.text(), "Pear");

    typed(&mut state, "", &options);
    assert_eq!(state.marked(&options), None, "nothing typed marks nothing");
    assert_eq!(state.apply(ComboInput::Leave, &options), Some(ComboOutcome::Cleared));
    assert_eq!((state.text(), state.picked()), ("", None));
    assert_eq!(state.apply(ComboInput::Leave, &options), None, "told once");
}

#[test]
fn a_list_opened_by_the_arrow_shows_everything_around_the_picked_option() {
    let options = fruit();
    let mut state = ComboState::new("Apple");
    state.apply(ComboInput::Toggle, &options);
    assert_eq!(state.shown(&options), [0, 1, 2, 3, 4]);
    assert_eq!(state.marked(&options), Some(2));
    assert_eq!(state.apply(ComboInput::Leave, &options), None, "it was only looked at");
    state.apply(ComboInput::Move(ComboMove::Next), &options);
    assert_eq!(
        (state.is_open(), state.marked(&options)),
        (true, Some(2)),
        "the first arrow opens it"
    );
    state.apply(ComboInput::Toggle, &options);
    assert!(!state.is_open());
}

#[test]
fn arrows_go_round_and_pages_stop_at_the_ends() {
    assert_eq!(moved(None, ComboMove::Next, 3), 0);
    assert_eq!(moved(None, ComboMove::Previous, 3), 2);
    assert_eq!(moved(Some(2), ComboMove::Next, 3), 0);
    assert_eq!(moved(Some(0), ComboMove::Previous, 3), 2);
    assert_eq!(moved(Some(1), ComboMove::PageDown, 3), 2);
    assert_eq!(moved(Some(30), ComboMove::PageUp, 40), 22);
    assert_eq!(moved(None, ComboMove::Next, 0), 0);
}

#[test]
fn a_mark_on_an_option_that_new_options_took_away_is_gone() {
    let options = ComboOptions::new(["a", "b", "c"]).filter(ComboFilter::Given);
    let mut state = ComboState::default();
    typed(&mut state, "x", &options);
    state.apply(ComboInput::Move(ComboMove::Previous), &options);
    assert_eq!(state.marked(&options), Some(2));
    let fewer = ComboOptions::new(["a"]).filter(ComboFilter::Given);
    assert_eq!(state.marked(&fewer), None);
    assert_eq!(state.apply(ComboInput::Enter, &fewer), Some(ComboOutcome::Entered));
    assert_eq!(state.apply(ComboInput::Pick(7), &fewer), None, "no such option");
}

#[test]
fn moving_in_an_empty_list_marks_nothing() {
    let options = ComboOptions::default();
    let mut state = ComboState::default();
    for step in [
        ComboMove::Next,
        ComboMove::Previous,
        ComboMove::PageDown,
        ComboMove::PageUp,
    ] {
        state.apply(ComboInput::Move(step), &options);
        state.apply(ComboInput::Move(step), &options);
        assert_eq!(state.marked(&options), None);
    }
}
