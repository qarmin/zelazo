use zelazo::{
    app::{App, Element, Space, Task, ViewCx},
    protocol::Server,
    shell::{ShellError, WindowOptions, run_app},
    widgets::{button, column, heading},
};

#[derive(Default)]
struct Counter {
    count: u32,
}

#[derive(Clone, Debug)]
enum Msg {
    Add,
}

impl App for Counter {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Add => self.count += 1,
        }
        Task::none()
    }

    fn view(&self, cx: &ViewCx) -> Element<Msg> {
        let count = heading("count", format!("Pressed {} times", self.count));
        let add = button(cx, "add", "Add one").on_press(Msg::Add);
        column(cx, "page", Space::Md, [count, add])
    }
}

fn main() -> Result<(), ShellError> {
    run_app(Counter::default(), WindowOptions::default(), Server::new)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use zelazo::test::Harness;

    use super::*;

    #[test]
    fn a_press_counts() {
        let mut h = Harness::new(Counter::default());
        h.click("add").unwrap();
        assert_eq!(h.text("count").as_deref(), Some("Pressed 1 times"));
        h.assert_clean();
    }
}
