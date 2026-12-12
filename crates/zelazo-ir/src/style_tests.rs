use super::*;

#[test]
fn a_token_is_made_from_an_owned_name_and_prints_as_it() {
    let name = format!("color.{}", "surface");
    let token = Token::from(name.clone());
    assert_eq!(token, Token::new("color.surface"));
    assert_eq!(token.to_string(), name);
}

#[test]
fn default_style_is_empty_and_layers_are_ordered() {
    assert_eq!(serde_json::to_string(&Style::default()).unwrap(), "{}");
    assert!(Layer::Base < Layer::Popup && Layer::Modal < Layer::Keyboard && Layer::Keyboard < Layer::Tooltip);
    assert!(Layer::Tooltip < Layer::Drag);
}

#[test]
fn a_border_width_and_square_corners_round_trip() {
    let mut style = Style::default();
    style.effects.border_width = Some(Px(2.0));
    style.effects.corners = Some(Corners::LEFT);
    let json = serde_json::to_string(&style).unwrap();
    assert_eq!(
        json,
        r#"{"border_width":2.0,"corners":{"top_left":true,"top_right":false,"bottom_right":false,"bottom_left":true}}"#
    );
    assert_eq!(serde_json::from_str::<Style>(&json).unwrap(), style);
    let partial: Style = serde_json::from_str(r#"{"corners":{"top_right":false}}"#).unwrap();
    assert_eq!(partial.effects.corners, Some(Corners::only(true, false, true, true)));
    let text = Style::default()
        .text_align(TextAlign::Center)
        .text_overflow(TextOverflow::Ellipsis);
    let json = serde_json::to_string(&text).unwrap();
    assert_eq!(
        json,
        r#"{"text":{"align":"center","vertical":"start","overflow":"ellipsis"}}"#
    );
    assert_eq!(serde_json::from_str::<Style>(&json).unwrap(), text);
    let short: Style = serde_json::from_str(r#"{"text":{"vertical":"end"}}"#).unwrap();
    assert_eq!(short, Style::default().text_vertical(TextAlign::End));
    let pressed = Style::default().shown_as(Shown::Pressed);
    assert_eq!(serde_json::to_string(&pressed).unwrap(), r#"{"shown":"pressed"}"#);
    let focused = Style::default().shown_as(Shown::Focused);
    assert_eq!(serde_json::to_string(&focused).unwrap(), r#"{"shown":"focused"}"#);
    let part = Style::default().part();
    assert_eq!(serde_json::to_string(&part).unwrap(), r#"{"part":true}"#);
    assert_eq!(serde_json::from_str::<Style>(r#"{"part":true}"#).unwrap(), part);
    let underlined = Style::default().text_decoration(TextDecoration::UNDERLINE);
    let json = serde_json::to_string(&underlined).unwrap();
    assert_eq!(json, r#"{"text_decoration":{"underline":true}}"#);
    assert_eq!(serde_json::from_str::<Style>(&json).unwrap(), underlined);
    let both: Style = serde_json::from_str(r#"{"text_decoration":{"underline":true,"line_through":true}}"#).unwrap();
    assert_eq!(both.effects.text_decoration.bits(), 0b11);
    serde_json::from_str::<Style>(r#"{"text_decoration":{"overline":true}}"#).unwrap_err();
    let ringless = Style::default().focus_ring(FocusRing::Hidden);
    let json = serde_json::to_string(&ringless).unwrap();
    assert_eq!(json, r#"{"focus_ring":"hidden"}"#);
    assert_eq!(serde_json::from_str::<Style>(&json).unwrap(), ringless);
}

#[test]
fn a_style_can_override_motion() {
    let mut style = Style::default();
    style.effects.motion = Some("motion.quick".into());
    let json = serde_json::to_string(&style).unwrap();
    assert_eq!(json, "{\"motion\":\"motion.quick\"}");
    assert_eq!(serde_json::from_str::<Style>(&json).unwrap(), style);
}

#[test]
fn tokens_round_trip_as_plain_strings() {
    let style = Style {
        fill: Some("color.surface".into()),
        ..Style::default()
    };
    let json = serde_json::to_string(&style).unwrap();
    assert_eq!(json, "{\"fill\":\"color.surface\"}");
    assert_eq!(serde_json::from_str::<Style>(&json).unwrap(), style);
}
