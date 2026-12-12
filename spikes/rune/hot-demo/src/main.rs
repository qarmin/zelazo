mod view;

use rune::AppSpec;

fn main() {
    rune::run(AppSpec::new("hot-demo", (800.0, 580.0), view::Form::default, view::view));
}
