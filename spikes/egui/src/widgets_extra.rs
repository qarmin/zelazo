use eframe::egui;
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use egui_tiles::{Behavior, TileId, Tiles, Tree, UiResponse};
use egui_ltreeview::TreeView;
use egui_plot::{Line, Plot, PlotPoints};

struct Tabs;

impl Behavior<String> for Tabs {
    fn tab_title_for_pane(&mut self, pane: &String) -> egui::WidgetText {
        pane.as_str().into()
    }

    fn pane_ui(&mut self, ui: &mut egui::Ui, _id: TileId, pane: &mut String) -> UiResponse {
        ui.label(format!("content of {pane}"));
        UiResponse::None
    }
}

pub struct Extra {
    dock: Tree<String>,
    md: CommonMarkCache,
}

impl Default for Extra {
    fn default() -> Self {
        let mut tiles = Tiles::default();
        let panes: Vec<_> = ["Tab 1", "Tab 2", "Tab 3"].into_iter().map(|n| tiles.insert_pane(n.to_string())).collect();
        let root = tiles.insert_horizontal_tile(panes);
        let dock = Tree::new(egui::Id::unique("dock"), root, tiles);
        Self { dock, md: CommonMarkCache::default() }
    }
}

impl Extra {
    pub fn show(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("third-party: egui_plot").strong());
        Plot::new("plot").height(120.0).show(ui, |p| {
            p.line(Line::new("sin", PlotPoints::from_explicit_callback(|x| x.sin(), 0.0..6.3, 100)));
        });
        ui.label(egui::RichText::new("third-party: egui_ltreeview").strong());
        TreeView::new(ui.make_persistent_id("tree")).show(ui, |b| {
            b.dir(0, "root");
            b.leaf(1, "leaf a");
            b.dir(2, "sub");
            b.leaf(3, "leaf b");
            b.close_dir();
            b.close_dir();
        });
        ui.label(egui::RichText::new("third-party: egui_tiles").strong());
        ui.allocate_ui(egui::vec2(ui.available_width(), 150.0), |ui| {
            self.dock.ui(&mut Tabs, ui);
        });
        ui.label(egui::RichText::new("third-party: egui_commonmark").strong());
        CommonMarkViewer::new().show(ui, &mut self.md, "# Markdown\n* item **bold** *italic*\n* `code`\n");
    }
}
