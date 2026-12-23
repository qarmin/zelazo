use zelazo_app::{App, DragMove, Element, Modifiers, PointerPress, ScrollOffset, Task, ViewCx};
use zelazo_ir::{Dimension, LayoutStyle, Position, Size};
use zelazo_test::Harness;
use zelazo_widgets::{Band, selection_band};

#[derive(Clone, Debug)]
enum Msg {
    Down(PointerPress),
    Moved(DragMove),
    Up(DragMove),
}

#[derive(Default)]
struct Board {
    band: Option<Band>,
    firsts: Vec<bool>,
    held: Vec<Modifiers>,
    chosen: Vec<usize>,
}

const CELL: f32 = 40.0;

fn at(x: f32, y: f32, width: f32, height: f32) -> LayoutStyle {
    LayoutStyle {
        position: Position::Absolute,
        inset: zelazo_ir::Edges {
            top: Some(y),
            left: Some(x),
            right: None,
            bottom: None,
        },
        size: Size {
            width: Dimension::Px(width),
            height: Dimension::Px(height),
        },
        ..LayoutStyle::default()
    }
}

impl App for Board {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Down(press) => self.band = Some(Band::begin(press, ScrollOffset::default())),
            Msg::Moved(drag) => {
                self.firsts.push(drag.started);
                self.held.push(drag.held);
                if let Some(band) = &mut self.band {
                    band.moved(drag, ScrollOffset::default());
                }
            }
            Msg::Up(drop) => {
                self.held.push(drop.held);
                if let Some(mut band) = self.band.take() {
                    band.end(drop, ScrollOffset::default());
                    let cell = f64::from(CELL);
                    self.chosen = (0..6)
                        .filter(|i| band.touches((*i % 3) as f64 * cell, (*i / 3) as f64 * cell, cell, cell))
                        .collect();
                }
            }
        }
        Task::none()
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        let cells = (0..6).map(|i| {
            Element::container(format!("cell-{i}")).layout(at((i % 3) as f32 * CELL, (i / 3) as f32 * CELL, CELL, CELL))
        });
        Element::container("board")
            .layout(at(0.0, 0.0, 3.0 * CELL, 2.0 * CELL))
            .with_children(cells)
            .with_children(self.band.iter().map(|band| selection_band("band", band)))
            .on_pointer_down(Msg::Down)
            .on_drag(Msg::Moved)
            .on_drop(Msg::Up)
    }
}

#[test]
fn a_drag_over_a_board_makes_a_band_that_touches_the_cells_it_covers() {
    let mut h = Harness::new(Board::default()).size(200, 120);
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    h.press_at((5.0, 5.0), ctrl, 1).unwrap();
    h.drag_to(50.0, 20.0).unwrap();
    h.drag_to(70.0, 60.0).unwrap();
    let band = h.app().band.unwrap();
    assert!(band.additive);
    assert_eq!(band.rect(), (5.0, 5.0, 65.0, 55.0));
    h.rect("band").unwrap();
    h.release((70.0, 60.0)).unwrap();
    assert_eq!(h.app().firsts, [true, false]);
    assert_eq!(h.app().chosen, [0, 1, 3, 4]);
    assert!(h.rect("band").is_err(), "the band goes away with the button");
}

#[test]
fn a_drag_and_its_drop_carry_the_modifiers_held_at_each_step_besides_those_of_the_press() {
    let mut h = Harness::new(Board::default()).size(200, 120);
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    let shift = Modifiers {
        shift: true,
        ..Modifiers::NONE
    };
    h.press_at((5.0, 5.0), Modifiers::NONE, 1).unwrap();
    h.drag_to(50.0, 20.0).unwrap();
    h.set_modifiers(ctrl);
    h.drag_to(60.0, 30.0).unwrap();
    h.set_modifiers(shift);
    h.release((60.0, 30.0)).unwrap();
    assert_eq!(h.app().held, [Modifiers::NONE, ctrl, shift]);
}
