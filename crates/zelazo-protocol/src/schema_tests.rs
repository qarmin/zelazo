use super::*;

#[test]
fn selectors_read_the_three_documented_shapes() {
    let key: SelectorDto = serde_json::from_str("{\"key\":\"save\"}").unwrap();
    let idx: SelectorDto = serde_json::from_str("{\"idx\":[0,2]}").unwrap();
    let point: SelectorDto = serde_json::from_str("{\"point\":{\"x\":1.5,\"y\":2}}").unwrap();
    assert_eq!(Selector::from(key), Selector::key("save"));
    assert_eq!(Selector::from(idx), Selector::idx(&[0, 2]));
    assert_eq!(Selector::from(point), Selector::Point(1.5, 2.0));
    let at: SelectorDto = serde_json::from_str("{\"at\":{\"key\":\"chart\",\"x\":3,\"y\":4}}").unwrap();
    assert_eq!(Selector::from(at), Selector::at("chart", 3.0, 4.0));
    serde_json::from_str::<SelectorDto>("{\"key\":\"a\",\"extra\":1}").unwrap_err();
    let find: SelectorDto =
        serde_json::from_str("{\"find\":{\"text\":\"Save\",\"role\":\"button\",\"within\":\"bar\"}}").unwrap();
    assert_eq!(
        Selector::from(find),
        Selector::Find(Find::text("Save").with_role(Role::Button).within("bar"))
    );
    serde_json::from_str::<SelectorDto>("{\"find\":{\"label\":\"Save\"}}").unwrap_err();
}

#[test]
fn inputs_are_chosen_by_action_and_keys_by_name_or_char() {
    let click: InputDto = serde_json::from_str("{\"action\":\"click\",\"target\":{\"key\":\"save\"}}").unwrap();
    assert_eq!(
        click,
        InputDto::Click {
            target: SelectorDto::Key("save".into()),
            modifiers: ModifiersDto::default(),
            clicks: None
        }
    );
    let drag: InputDto =
        serde_json::from_str("{\"action\":\"drag\",\"from\":{\"point\":{\"x\":1,\"y\":2}},\"to\":{\"key\":\"end\"}}")
            .unwrap();
    assert_eq!(
        drag,
        InputDto::Drag {
            from: SelectorDto::Point { x: 1.0, y: 2.0 },
            to: SelectorDto::Key("end".into()),
            ms: None,
            button: ButtonDto::Primary,
        }
    );
    let key: InputDto =
        serde_json::from_str("{\"action\":\"key\",\"key\":\"tab\",\"modifiers\":{\"shift\":true}}").unwrap();
    assert_eq!(
        key,
        InputDto::Key {
            key: KeyDto::Tab,
            modifiers: ModifiersDto {
                shift: true,
                ..ModifiersDto::default()
            }
        }
    );
    let letter: InputDto = serde_json::from_str("{\"action\":\"key\",\"key\":{\"char\":\"a\"}}").unwrap();
    assert_eq!(
        letter,
        InputDto::Key {
            key: KeyDto::Char('a'),
            modifiers: ModifiersDto::default()
        }
    );
    let up: InputDto = serde_json::from_str("{\"action\":\"key_up\",\"key\":{\"char\":\"j\"}}").unwrap();
    assert_eq!(
        up,
        InputDto::KeyUp {
            key: KeyDto::Char('j'),
            modifiers: ModifiersDto::default()
        }
    );
    assert_eq!(
        serde_json::from_str::<InputDto>("{\"action\":\"pointer_leave\"}").unwrap(),
        InputDto::PointerLeave
    );
    serde_json::from_str::<InputDto>("{\"action\":\"teleport\"}").unwrap_err();
    let dropped: InputDto =
        serde_json::from_str("{\"action\":\"drop_files\",\"target\":{\"key\":\"zone\"},\"paths\":[\"/tmp/a\"]}")
            .unwrap();
    assert!(matches!(dropped, InputDto::DropFiles { paths, .. } if paths == ["/tmp/a"]));
    let pinched: InputDto =
        serde_json::from_str("{\"action\":\"pinch\",\"target\":{\"key\":\"photo\"},\"scale\":1.5}").unwrap();
    assert!(matches!(pinched, InputDto::Pinch { scale, .. } if (scale - 1.5).abs() < f32::EPSILON));
    let turned: InputDto =
        serde_json::from_str("{\"action\":\"pinch\",\"target\":{\"key\":\"photo\"},\"rotation\":0.5}").unwrap();
    assert!(
        matches!(turned, InputDto::Pinch { scale, rotation, .. } if (scale - 1.0).abs() < f32::EPSILON && (rotation - 0.5).abs() < f32::EPSILON)
    );
}

#[test]
fn theme_choices_are_builtin_names_or_toml_text() {
    let builtin: SetParams = serde_json::from_str("{\"theme\":{\"builtin\":\"light\"}}").unwrap();
    assert_eq!(builtin.theme, Some(ThemeDto::Builtin("light".into())));
    let toml: SetParams = serde_json::from_str("{\"theme\":{\"toml\":\"format = 1\"}}").unwrap();
    assert!(matches!(toml.theme, Some(ThemeDto::Toml(_))));
}
