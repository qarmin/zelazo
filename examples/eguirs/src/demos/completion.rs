use zelazo_app::{Element, Key, Space, Task, ViewCx};
use zelazo_widgets::{
    CompletionInput, CompletionQuery, CompletionState, ElementExt, Suggestion, column, label, muted, text_area,
    with_completion,
};

pub const PROMPT_KEY: &str = "cp-prompt";

const COMMANDS: [(&str, &str); 6] = [
    ("/clear", "Forget the conversation"),
    ("/compact", "Shorten the conversation"),
    ("/help", "List the commands"),
    ("/history", "Show what was sent"),
    ("/model", "Pick who answers"),
    ("/quit", "Leave"),
];
const PEOPLE: [&str; 5] = ["@Ada", "@Alan", "@Barbara", "@Edsger", "@Grace"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Text(String),
    Complete(CompletionInput),
    Send,
}

#[derive(Default)]
pub struct State {
    text: String,
    sent: Option<String>,
    completion: CompletionState,
}

/// Commands only at the start of the text, people anywhere after an `@`.
fn suggest(query: &CompletionQuery) -> Vec<Suggestion> {
    let word = query.word.to_lowercase();
    if word.starts_with('/') && query.range.start == 0 {
        let commands = COMMANDS.into_iter().filter(|(command, _)| command.starts_with(&word));
        return commands
            .map(|(command, note)| Suggestion::new(format!("{command} ")).note(note))
            .collect();
    }
    if word.starts_with('@') {
        let people = PEOPLE.into_iter().filter(|name| name.to_lowercase().starts_with(&word));
        return people.map(|name| Suggestion::new(format!("{name} "))).collect();
    }
    Vec::new()
}

impl State {
    pub fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Text(text) => self.text = text,
            Msg::Send => self.sent = Some(std::mem::take(&mut self.text)),
            Msg::Complete(input) => {
                if let Some(completed) = self.completion.apply(input) {
                    return completed.into_field(PROMPT_KEY);
                }
            }
        }
        Task::none()
    }

    pub fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let prompt = with_completion(
            cx,
            PROMPT_KEY,
            &self.completion,
            CompletionQuery::in_text(cx, PROMPT_KEY, &self.text, |char| !char.is_whitespace()),
            suggest,
            |list| {
                text_area(cx, PROMPT_KEY, "Prompt", self.text.clone())
                    .placeholder("Type / for commands or @ for people")
                    .build_with_popup(list)
                    .on_input(Msg::Text)
                    .on_key(|key, modifiers| (key == Key::Enter && !modifiers.shift).then_some(Msg::Send))
            },
            Msg::Complete,
        );
        let sent = self.sent.as_ref().map(|sent| muted("cp-sent", format!("Sent: {sent}")));
        column(
            cx,
            "completion",
            Space::Sm,
            [
                label("cp-title", "A list of suggestions for the word at the caret."),
                prompt,
                muted(
                    "cp-hint",
                    "Up and Down choose, Enter or Tab takes, Escape closes; Enter without a list sends.",
                ),
            ]
            .into_iter()
            .chain(sent),
        )
    }
}
