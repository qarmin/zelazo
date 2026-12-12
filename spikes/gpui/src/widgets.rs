use crate::harness::Harness;
use gpui::{
    AnyElement, AnyView, App, Context, Entity, IntoElement, ParentElement, Render, SharedString, Styled, Window, div, prelude::*, px,
    relative,
};
use gpui_component::{
    ActiveTheme as _, Disableable as _, WindowExt as _, h_flex, v_flex,
    accordion::Accordion,
    alert::Alert,
    avatar::Avatar,
    badge::Badge,
    breadcrumb::{Breadcrumb, BreadcrumbItem},
    button::{Button, ButtonVariants as _},
    chart::{BarChart, LineChart},
    checkbox::Checkbox,
    color_picker::{ColorPicker, ColorPickerState},
    date_picker::{DatePicker, DatePickerState},
    description_list::{DescriptionItem, DescriptionList},
    input::{Input, InputState, NumberInput, Textarea, TextareaState},
    kbd::Kbd,
    label::Label,
    link::Link,
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenuItem},
    notification::Notification,
    pagination::Pagination,
    popover::Popover,
    progress::{Progress, ProgressCircle},
    radio::{Radio, RadioGroup},
    rating::Rating,
    resizable::{h_resizable, resizable_panel},
    select::{SearchableVec, Select, SelectState},
    separator::Separator,
    skeleton::Skeleton,
    slider::{Slider, SliderState, SliderValue},
    spinner::Spinner,
    switch::Switch,
    tab::{Tab, TabBar},
    table::{Column, DataTable, TableDelegate, TableState},
    tag::Tag,
    tooltip::Tooltip,
    tree::{TreeItem, TreeState, tree},
};

struct DemoTable;

impl TableDelegate for DemoTable {
    fn columns_count(&self, _: &App) -> usize {
        3
    }
    fn rows_count(&self, _: &App) -> usize {
        1000
    }
    fn column(&self, ix: usize, _: &App) -> Column {
        match ix {
            0 => Column::new("id", "ID").width(px(80.0)).sortable(),
            1 => Column::new("name", "Name").width(px(160.0)).resizable(true),
            _ => Column::new("value", "Value").width(px(120.0)),
        }
    }
    fn render_td(&mut self, row: usize, col: usize, _: &mut Window, _: &mut Context<TableState<Self>>) -> impl IntoElement {
        let r = spike_common::data::row(row);
        match col {
            0 => r.id.to_string(),
            1 => r.name,
            _ => format!("{:.2}", r.value),
        }
    }
}

pub struct Widgets {
    h: Harness,
    input: Entity<InputState>,
    password: Entity<InputState>,
    number: Entity<InputState>,
    textarea: Entity<TextareaState>,
    select: Entity<SelectState<SearchableVec<&'static str>>>,
    slider: Entity<SliderState>,
    range: Entity<SliderState>,
    date: Entity<DatePickerState>,
    color: Entity<ColorPickerState>,
    tree: Entity<TreeState>,
    table: Entity<TableState<DemoTable>>,
    tab: usize,
    radio: usize,
    checked: bool,
    on: bool,
    page: usize,
    rating: usize,
    open_accordion: Option<usize>,
}

pub fn build(h: &Harness, w: &mut Window, cx: &mut App) -> AnyView {
    let h = h.clone();
    cx.new(|cx| {
        let tree_items = vec![
            TreeItem::new("src", "src").children(vec![TreeItem::new("main", "main.rs"), TreeItem::new("lib", "lib.rs")]),
            TreeItem::new("cargo", "Cargo.toml"),
        ];
        Widgets {
            h,
            input: cx.new(|cx| InputState::new(w, cx).placeholder("text input")),
            password: cx.new(|cx| InputState::new(w, cx).masked(true).default_value("secret")),
            number: cx.new(|cx| InputState::new(w, cx).default_value("5")),
            textarea: cx.new(|cx| TextareaState::new(w, cx).default_value("text area\nsecond line")),
            select: cx.new(|cx| SelectState::new(SearchableVec::new(vec!["Rust", "Go", "C++", "Zig"]), None, w, cx)),
            slider: cx.new(|_| SliderState::new().min(0.0).max(100.0).default_value(30.0)),
            range: cx.new(|_| SliderState::new().min(0.0).max(100.0).default_value(SliderValue::Range(20.0, 70.0))),
            date: cx.new(|cx| DatePickerState::new(w, cx)),
            color: cx.new(|cx| ColorPickerState::new(w, cx)),
            tree: cx.new(|cx| TreeState::new(cx).items(tree_items)),
            table: cx.new(|cx| TableState::new(DemoTable, w, cx)),
            tab: 0,
            radio: 0,
            checked: true,
            on: false,
            page: 1,
            rating: 3,
            open_accordion: None,
        }
    })
    .into()
}

fn section(title: &str, body: impl IntoElement) -> AnyElement {
    v_flex().gap_2().p_3().w(px(360.0)).border_1().border_color(gpui::rgb(0x3a3d45)).rounded_md().child(Label::new(title.to_string()).text_sm()).child(body).into_any_element()
}

impl Render for Widgets {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.h.begin("widgets");
        let this = cx.entity();
        let line = vec![("a", 1.0), ("b", 3.0), ("c", 2.0), ("d", 5.0)];
        let sections: Vec<AnyElement> = vec![
            section("Buttons", h_flex().gap_2().flex_wrap().child(Button::new("b1").label("Default")).child(Button::new("b2").primary().label("Primary")).child(Button::new("b3").danger().label("Danger")).child(Button::new("b4").outline().label("Outline")).child(Button::new("b5").label("Disabled").disabled(true))),
            section("Checkbox / Radio / Switch", v_flex().gap_2()
                .child(Checkbox::new("c1").label("Checkbox").checked(self.checked).on_click(cx.listener(|t, v: &bool, _, cx| { t.checked = *v; cx.notify(); })))
                .child(RadioGroup::horizontal("rg").selected_index(Some(self.radio)).child(Radio::new("r0").label("A")).child(Radio::new("r1").label("B")).on_click(cx.listener(|t, v: &usize, _, cx| { t.radio = *v; cx.notify(); })))
                .child(Switch::new("sw").label("Switch").checked(self.on).on_click(cx.listener(|t, v: &bool, _, cx| { t.on = *v; cx.notify(); })))),
            section("Slider / Range slider", v_flex().gap_3().child(Slider::new(&self.slider)).child(Slider::new(&self.range))),
            section("Text / Password / Number / TextArea", v_flex().gap_2().child(Input::new(&self.input)).child(Input::new(&self.password)).child(NumberInput::new(&self.number)).child(Textarea::new(&self.textarea).h(px(80.0)))),
            section("Select (dropdown)", Select::new(&self.select).placeholder("Pick")),
            section("Tabs", v_flex().gap_2().child(TabBar::new("tabs").selected_index(self.tab).child(Tab::new().label("One")).child(Tab::new().label("Two")).child(Tab::new().label("Three")).on_click(cx.listener(|t, ix: &usize, _, cx| { t.tab = *ix; cx.notify(); }))).child(Label::new(format!("tab {}", self.tab)))),
            section("Tooltip / Popover / Context menu / Dropdown menu", v_flex().gap_2()
                .child(Button::new("tt").label("Hover me").tooltip("A tooltip"))
                .child(Popover::new("pop").trigger(Button::new("popb").label("Popover")).content(|_, _, _| Label::new("popover content")))
                .child(div().id("ctx").p_2().border_1().border_color(gpui::rgb(0x4a4d55)).child("Right-click me").context_menu(|m, _, _| m.menu("Copy", Box::new(gpui_component::input::Copy)).menu("Paste", Box::new(gpui_component::input::Paste))))
                .child(Button::new("dd").label("Dropdown menu").dropdown_menu(|m, _, _| m.menu("Item 1", Box::new(gpui_component::input::Copy)).menu("Item 2", Box::new(gpui_component::input::Paste))))),
            section("Dialog / Notification", h_flex().gap_2()
                .child(Button::new("dlg").label("Open dialog").on_click(|_, w, cx| w.open_dialog(cx, |d, _, _| d.title("Dialog").child("Modal body"))))
                .child(Button::new("note").label("Notify").on_click(|_, w, cx| w.push_notification(Notification::new().message("Hello"), cx)))),
            section("Date picker / Color picker", v_flex().gap_2().child(DatePicker::new(&self.date)).child(ColorPicker::new(&self.color))),
            section("Progress / Circle / Spinner / Skeleton", v_flex().gap_2().child(Progress::new("pg").value(55.0)).child(h_flex().gap_3().child(ProgressCircle::new("pc").value(70.0)).child(Spinner::new()).child(Skeleton::new().w(px(120.0)).h(px(16.0))))),
            section("Tree", div().h(px(120.0)).child(tree(&self.tree, |ix, item, _sel, _w, _cx| gpui_component::list::ListItem::new(ix).pl(px(8.0 + 12.0 * item.depth() as f32)).child(item.item().label.clone())))),
            section("Table (virtual, sortable, resizable cols)", div().h(px(220.0)).child(DataTable::new(&self.table))),
            section("Split pane", div().h(px(80.0)).child(h_resizable("split").child(resizable_panel().child(div().p_2().child("left"))).child(resizable_panel().child(div().p_2().child("right"))))),
            section("Badge / Tag / Avatar / Kbd / Link / Rating", v_flex().gap_2()
                .child(h_flex().gap_2().child(Badge::new().count(3).child(Avatar::new().name("Jan Kowalski"))).child(Tag::primary().child("tag")).child(Tag::danger().child("danger")))
                .child(h_flex().gap_2().child(Kbd::new(gpui::Keystroke::parse("cmd-k").expect("kbd"))).child(Link::new("lnk").href("https://example.com").child("link")))
                .child(Rating::new("rt").value(self.rating).on_click(cx.listener(|t, v: &usize, _, cx| { t.rating = *v; cx.notify(); })))),
            section("Breadcrumb / Pagination / Alert / Separator", v_flex().gap_2()
                .child(Breadcrumb::new().child(BreadcrumbItem::new("Home")).child(BreadcrumbItem::new("Docs")))
                .child(Pagination::new("pager").current_page(self.page).total_pages(10).on_click(cx.listener(|t, p: &usize, _, cx| { t.page = *p; cx.notify(); })))
                .child(Alert::info("al", "An info alert"))
                .child(Separator::horizontal())),
            section("Accordion / Description list", v_flex().gap_2()
                .child(Accordion::new("acc").item(|i| i.title("Section A").open(true).child("Body A")).on_toggle_click(cx.listener(|t, open: &[usize], _, cx| { t.open_accordion = open.first().copied(); cx.notify(); })))
                .child(DescriptionList::new().child(DescriptionItem::new("Name").value("gpui")).child(DescriptionItem::new("License").value("Apache-2.0")))),
            section("Line / Bar chart", v_flex().gap_2()
                .child(div().h(px(120.0)).child(LineChart::new(line.clone()).x(|d: &(&str, f64)| SharedString::from(d.0)).y(|d: &(&str, f64)| d.1)))
                .child(div().h(px(120.0)).child(BarChart::new(line).band(|d: &(&str, f64)| SharedString::from(d.0)).label(|d: &(&str, f64)| SharedString::from(d.0)).value(|d: &(&str, f64)| d.1)))),
        ];
        let _ = (this, relative(1.0), Tooltip::new("x"), PopupMenuItem::separator(), cx.theme());
        div()
            .id("page")
            .size_full()
            .overflow_y_scroll()
            .child(h_flex().flex_wrap().items_start().gap_3().p_3().children(sections))
            .children(self.h.debug_overlay(window))
            .child(self.h.end_marker())
    }
}
