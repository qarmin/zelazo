use crate::app::Message;
use iced::widget::{Row, button, checkbox, column, container, pick_list, progress_bar, row, scrollable, slider, text, text_input, toggler};
use iced::{Color, Element, Length};
use spike_common::{Args, UiKind, UiMode, page_at, widget_text};

const CHOICES: [&str; 3] = ["choice 0", "choice 1", "choice 2"];

/// The `ui` scenario: a page of `--count` widgets of one kind with something changing every frame, see `UiMode`.
#[derive(Default)]
pub struct UiState {
    pub frame: u64,
    pub page: usize,
    texts: Vec<String>,
}

impl UiState {
    pub fn new(count: usize) -> Self {
        Self { frame: 0, page: 0, texts: vec!["text".to_owned(); count] }
    }

    pub fn view(&self, args: &Args, t: f64) -> Element<'_, Message> {
        let (mode, count) = (args.ui_mode, args.count);
        let page = page_at(mode, t);
        let kind = if mode == UiMode::Switch && page == 1 { UiKind::Label } else { args.ui_kind };
        let progress = if mode == UiMode::Progress { (t * 0.5 % 1.0) as f32 } else { 0.4 };
        let widgets = (0..count).map(|index| {
            let label = widget_text(mode, kind, index, self.frame);
            let element: Element<'_, Message> = match kind {
                UiKind::Label => text(label).into(),
                UiKind::Button => button(text(label)).on_press(Message::Noop).into(),
                UiKind::Checkbox => checkbox(index % 2 == 0).label(label).on_toggle(|_| Message::Noop).into(),
                UiKind::TextEdit => text_input(&label, &self.texts[index]).on_input(|_| Message::Noop).width(120).into(),
                UiKind::Slider => row![slider(0.0..=100.0, 30.0, |_| Message::Noop).width(100), text(label)].spacing(6).into(),
                UiKind::Progress => progress_bar(0.0..=1.0, (index % 10) as f32 / 10.0).length(100).into(),
                UiKind::Switch => toggler(index % 2 == 0).label(label).on_toggle(|_| Message::Noop).into(),
                UiKind::Card => {
                    let swatch = container(text(""))
                        .width(12)
                        .height(12)
                        .style(move |_| container::Style::default().background(Color::from_rgb8((index * 37 % 255) as u8, (index * 91 % 255) as u8, 160)));
                    let actions = row![checkbox(index % 2 == 0).label("on").on_toggle(|_| Message::Noop), button(text("open")).on_press(Message::Noop)].spacing(6);
                    container(
                        column![
                            row![swatch, text(label)].spacing(6),
                            text("a short description of the card"),
                            actions,
                            progress_bar(0.0..=1.0, (index % 10) as f32 / 10.0).length(190),
                        ]
                        .spacing(4),
                    )
                    .padding(6)
                    .width(210)
                    .style(move |_| container::Style::default().background(Color::from_rgb8(40 + (index % 8) as u8 * 4, 42, 48)))
                    .into()
                }
                UiKind::Combo => pick_list(&CHOICES[..], Some(CHOICES[index % 3]), |_| Message::Noop).width(110).into(),
            };
            element
        });
        let body = scrollable(Row::with_children(widgets).spacing(6).wrap()).width(Length::Fill).height(Length::Fill);
        let page = column![
            row![text(format!("frame {}", self.frame)), progress_bar(0.0..=1.0, progress).length(200)].spacing(12),
            body,
        ]
        .spacing(8)
        .padding(8);
        let shade = if mode == UiMode::Full { 0.08 + (self.frame * 5 % 60) as f32 / 400.0 } else { 0.1 };
        container(page)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style::default().background(Color::from_rgb(shade, 0.1, 0.12)))
            .into()
    }
}
