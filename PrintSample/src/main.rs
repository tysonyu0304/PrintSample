#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod addin;
mod cad;
mod orca;
mod viewport;

use cad::{Engine, Format, Report};
use eframe::egui::{
    self, Button, Color32, FontData, FontDefinitions, FontFamily, Frame, Label, RichText,
    ScrollArea, Stroke, Vec2,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use viewport::Viewport;

const INK: Color32 = Color32::from_rgb(224, 236, 240);
const MUTED: Color32 = Color32::from_rgb(151, 178, 190);
const MINT: Color32 = Color32::from_rgb(111, 224, 195);
const PANEL: Color32 = Color32::from_rgb(20, 34, 44);
const BACKGROUND: Color32 = Color32::from_rgb(15, 26, 35);
const AMBER: Color32 = Color32::from_rgb(244, 193, 115);
const ORCA_PLATES: &[(&str, &str)] = &[
    ("", "依切片預設"),
    ("Textured PEI Plate", "紋理 PEI 板"),
    ("High Temp Plate", "光滑高溫板"),
    ("Cool Plate", "光滑低溫板"),
    ("Textured Cool Plate", "紋理低溫板"),
    ("Supertack Plate", "SuperTack 低溫板"),
    ("Engineering Plate", "工程板"),
];

fn main() -> eframe::Result {
    eframe::run_native(
        "PrintSample",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1150.0, 740.0])
                .with_min_inner_size([910.0, 630.0])
                .with_drag_and_drop(true),
            ..Default::default()
        },
        Box::new(|context| {
            let mut fonts = FontDefinitions::default();
            let windows = std::env::var_os("SystemRoot").map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
            if let Ok(data) = std::fs::read(windows.join(r"Fonts\msjh.ttc")) {
                fonts.font_data.insert("JhengHei".into(), FontData::from_owned(data).into());
                fonts.families.entry(FontFamily::Proportional).or_default().push("JhengHei".into());
            }
            context.egui_ctx.set_fonts(fonts);
            let mut style = (*context.egui_ctx.style()).clone();
            style.spacing.item_spacing = Vec2::new(9.0, 9.0);
            style.spacing.button_padding = Vec2::new(12.0, 6.0);
            style.visuals = egui::Visuals::dark();
            style.visuals.override_text_color = Some(INK);
            style.visuals.panel_fill = BACKGROUND;
            style.visuals.faint_bg_color = PANEL;
            style.visuals.selection.bg_fill = Color32::from_rgb(35, 83, 82);
            style.visuals.widgets.inactive.bg_fill = PANEL;
            style.visuals.widgets.inactive.weak_bg_fill = PANEL;
            style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(31, 54, 65);
            style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(31, 54, 65);
            style.visuals.widgets.active.bg_fill = Color32::from_rgb(35, 83, 82);
            context.egui_ctx.set_style(style);
            let mut app = App::new();
            app.add(std::env::args_os().skip(1).map(PathBuf::from));
            Ok(Box::new(app))
        }),
    )
}

#[derive(Default)]
struct Settings {
    use_freecad: bool,
    python: PathBuf,
    plugin: PathBuf,
    plate: &'static str,
    bundled_freecad: Option<(PathBuf, PathBuf)>,
}

impl Settings {
    fn path() -> Option<PathBuf> {
        Some(PathBuf::from(std::env::var_os("APPDATA")?).join("PrintSample").join("engine.txt"))
    }

    fn load() -> Self {
        let file = Self::path().and_then(|path| std::fs::read_to_string(path).ok()).unwrap_or_default();
        let mut lines = file.lines();
        let bundled_freecad = std::env::current_exe().ok().and_then(|exe| {
            let root = exe.parent()?;
            let python = root.join("FreeCAD/bin/python.exe");
            let plugin = root.join("SolidWorksImport/sw2fc/convert.py");
            (python.is_file() && plugin.is_file()).then_some((python, plugin))
        });
        Self {
            use_freecad: match lines.next() {
                Some("FreeCAD") => true,
                Some("SOLIDWORKS") => false,
                _ => bundled_freecad.is_some(),
            },
            python: PathBuf::from(lines.next().unwrap_or_default()),
            plugin: PathBuf::from(lines.next().unwrap_or_default()),
            plate: {
                let saved = lines.next();
                ORCA_PLATES.iter().map(|&(key, _)| key)
                    .find(|&key| Some(key) == saved).unwrap_or_default()
            },
            bundled_freecad,
        }
    }

    fn store(&self) -> std::io::Result<()> {
        if let Some(path) = Self::path() {
            if let Some(directory) = path.parent() {
                std::fs::create_dir_all(directory)?;
            }
            let name = if self.use_freecad { "FreeCAD" } else { "SOLIDWORKS" };
            std::fs::write(path, format!("{name}\n{}\n{}\n{}\n", self.python.display(), self.plugin.display(), self.plate))?;
        }
        Ok(())
    }

    fn engine(&self) -> Engine {
        if self.use_freecad {
            let (python, plugin) = self.freecad_paths();
            Engine::FreeCad { python: python.to_path_buf(), plugin: plugin.to_path_buf() }
        } else {
            Engine::SolidWorks
        }
    }

    fn freecad_paths(&self) -> (&Path, &Path) {
        if let Some((python, plugin)) = &self.bundled_freecad {
            let python = if self.python.is_file() { &self.python } else { python };
            let plugin = if self.plugin.is_file() { &self.plugin } else { plugin };
            return (python, plugin);
        }
        (&self.python, &self.plugin)
    }

    fn ready(&self) -> bool {
        let (python, plugin) = self.freecad_paths();
        !self.use_freecad || (python.is_file() && plugin.is_file())
    }
}

struct Entry {
    source: PathBuf,
    output: Option<Report>,
    checked: bool,
}

enum Event {
    Preview(PathBuf, Report),
    Export(PathBuf, Report),
    OrcaModel(PathBuf, Report, OrcaAction),
    SlicePresets(Result<bool, String>),
    Status(String),
    Done,
}

#[derive(Clone, Copy)]
enum OrcaAction {
    Open,
    Slice,
    Presets,
}

struct App {
    settings: Settings,
    entries: Vec<Entry>,
    selected: usize,
    format: Format,
    output: Option<PathBuf>,
    status: String,
    work: Option<Receiver<Event>>,
    progress: Option<(usize, usize, usize)>,
    preview: Option<(PathBuf, Report)>,
    viewport: Viewport,
    loading_preview: bool,
    auto_preview_pending: bool,
}

impl App {
    fn new() -> Self {
        Self {
            settings: Settings::load(),
            entries: Vec::new(),
            selected: 0,
            format: Format::ThreeMf,
            output: None,
            status: String::new(),
            work: None,
            progress: None,
            preview: None,
            viewport: Viewport::default(),
            loading_preview: false,
            auto_preview_pending: false,
        }
    }

    fn add(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        let first_new = self.entries.len();
        let mut skipped = 0;
        let mut added = 0;
        for path in paths {
            let path = std::path::absolute(path);
            let Ok(path) = path else { skipped += 1; continue };
            if !cad::accepted(&path) || !path.is_file() {
                skipped += 1;
                continue;
            }
            if self.entries.iter().any(|entry| entry.source == path) {
                continue;
            }
            self.entries.push(Entry { source: path, output: None, checked: true });
            added += 1;
        }
        if added > 0 {
            self.selected = first_new;
            self.viewport.reset();
            self.auto_preview_pending = true;
        }
        if added + skipped > 0 {
            self.status = if skipped > 0 {
                format!("已加入 {added} 個零件，略過 {skipped} 個無法讀取或格式不符的檔案。")
            } else {
                format!("已加入 {added} 個零件。")
            };
        }
    }

    fn open_files(&mut self) {
        if let Some(paths) = rfd::FileDialog::new().add_filter("SOLIDWORKS 零件", &["sldprt"]).pick_files() {
            self.add(paths);
        }
    }

    fn remove_entry(&mut self, index: usize) {
        self.entries.remove(index);
        if index == self.selected {
            self.selected = self.selected.min(self.entries.len().saturating_sub(1));
            self.preview = None;
            self.viewport.reset();
            self.auto_preview_pending = !self.entries.is_empty();
        } else if index < self.selected {
            self.selected -= 1;
        }
        self.status = "已從清單移除零件。".into();
    }

    fn settings_changed(&mut self) {
        self.preview = None;
        self.viewport.reset();
        self.auto_preview_pending = !self.entries.is_empty();
        if let Err(error) = self.settings.store() {
            self.status = format!("無法儲存下次使用的引擎設定。{error}");
        }
    }

    fn start(&mut self, ctx: &egui::Context, export_checked: Option<bool>) {
        let Some(entry) = self.entries.get(self.selected) else { return };
        let (sender, receiver) = mpsc::channel();
        let engine = self.settings.engine();
        let ctx = ctx.clone();
        if let Some(checked) = export_checked {
            let entries: Vec<_> = if checked {
                self.entries.iter_mut().filter(|entry| entry.checked).collect()
            } else {
                vec![&mut self.entries[self.selected]]
            };
            if entries.is_empty() { return; }
            let tasks: Vec<_> = entries.into_iter().map(|entry| {
                entry.output = None;
                let folder = self.output.clone()
                    .or_else(|| entry.source.parent().map(Path::to_path_buf))
                    .unwrap_or_default();
                (entry.source.clone(), folder)
            }).collect();
            let format = self.format;
            self.progress = Some((0, tasks.len(), 0));
            self.status = format!("正在匯出 {} 個零件…", tasks.len());
            std::thread::spawn(move || {
                for (file, folder) in tasks {
                    let result = cad::run(&engine, &file, Some((&folder, format)));
                    if sender.send(Event::Export(file, result)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
                let _ = sender.send(Event::Done);
                ctx.request_repaint();
            });
        } else {
            let file = entry.source.clone();
            self.auto_preview_pending = false;
            self.loading_preview = true;
            self.preview = None;
            self.viewport.reset();
            self.status = "正在載入 3D 預覽…".into();
            std::thread::spawn(move || {
                let report = cad::run(&engine, &file, None);
                let _ = sender.send(Event::Preview(file, report));
                let _ = sender.send(Event::Done);
                ctx.request_repaint();
            });
        }
        self.work = Some(receiver);
    }

    fn choose_orca(&mut self) -> Option<PathBuf> {
        let path = rfd::FileDialog::new().add_filter("OrcaSlicer", &["exe"]).pick_file()?;
        if let Err(error) = orca::remember(&path) {
            self.status = format!("無法儲存 OrcaSlicer 路徑。{error}");
        }
        Some(path)
    }

    fn start_orca(&mut self, ctx: &egui::Context, action: OrcaAction) {
        let Some(exe) = orca::find().or_else(|| self.choose_orca()) else { return };
        let file = self.entries.get(self.selected).map(|entry| entry.source.clone());
        let engine = self.settings.engine();
        let plate = self.settings.plate;
        let context = ctx.clone();
        let (sender, receiver) = mpsc::channel();
        self.work = Some(receiver);
        self.progress = None;
        self.status = match action {
            OrcaAction::Open => "正在匯出 OrcaSlicer 預覽用的 3MF…",
            _ => "正在準備 OrcaSlicer 切片設定…",
        }.into();
        std::thread::spawn(move || {
            match (action, file) {
                (OrcaAction::Presets, _) => {
                    let _ = sender.send(Event::SlicePresets(orca::choose_presets(&exe)));
                }
                (OrcaAction::Open, Some(file)) => {
                    let result = orca::open_model(&engine, &file, &exe);
                    let _ = sender.send(Event::OrcaModel(file, result, action));
                }
                (OrcaAction::Slice, Some(file)) => {
                    let result = orca::slice(&engine, &file, &exe, plate, |note| {
                        let _ = sender.send(Event::Status(note.to_owned()));
                        context.request_repaint();
                    });
                    let _ = sender.send(Event::OrcaModel(file, result, action));
                }
                (_, None) => {}
            }
            let _ = sender.send(Event::Done);
            context.request_repaint();
        });
    }

    fn run_addin_setup(&mut self, ctx: &egui::Context, uninstall: bool) {
        let (sender, receiver) = mpsc::channel();
        let context = ctx.clone();
        self.work = Some(receiver);
        self.progress = None;
        self.status = if uninstall { "正在移除 SOLIDWORKS 外掛…" } else { "正在啟動 SOLIDWORKS 外掛安裝程式…" }.into();
        std::thread::spawn(move || {
            let status = match addin::run_setup(uninstall) {
                Ok(()) if uninstall => "已移除 SOLIDWORKS 外掛。".into(),
                Ok(()) => "外掛已安裝。請從 SOLIDWORKS 的「工具 → 增益集」啟用 PrintSample。".into(),
                Err(error) => error,
            };
            let _ = sender.send(Event::Status(status));
            let _ = sender.send(Event::Done);
            context.request_repaint();
        });
    }

    fn poll(&mut self) {
        while let Some(work) = &self.work {
            match work.try_recv() {
                Ok(Event::Preview(file, report)) => {
                    self.status = if report.mesh.is_some() { "預覽已載入。" } else { "預覽載入失敗。" }.into();
                    self.preview = Some((file, report));
                    self.loading_preview = false;
                }
                Ok(Event::Export(file, report)) => {
                    if let Some((done, total, written)) = &mut self.progress {
                        *done += 1;
                        *written += report.outputs.len();
                        self.status = format!("已處理 {done} / {total} 個零件，產生 {written} 個檔案。");
                    }
                    if let Some(entry) = self.entries.iter_mut().find(|entry| entry.source == file) {
                        entry.output = Some(report);
                    }
                }
                Ok(Event::OrcaModel(file, report, action)) => {
                    if report.errors.is_empty() && report.outputs.is_empty() {
                        self.status = "已取消切片設定。".into();
                        continue;
                    }
                    self.status = if matches!(action, OrcaAction::Open) {
                        if report.errors.is_empty() {
                            "已將 3MF 交給 OrcaSlicer，可以在準備頁檢查模型。".into()
                        } else {
                            "匯出或開啟 OrcaSlicer 時發生問題，請查看零件的輸出結果。".into()
                        }
                    } else if report.errors.is_empty() {
                        "切片完成，正在開啟 OrcaSlicer 預覽。".into()
                    } else {
                        "切片或開啟預覽時發生問題，詳細資訊顯示在零件的輸出結果。".into()
                    };
                    if let Some(entry) = self.entries.iter_mut().find(|entry| entry.source == file) {
                        entry.output = Some(report);
                    }
                }
                Ok(Event::SlicePresets(result)) => {
                    self.status = match result {
                        Ok(true) => "已記住 OrcaSlicer 切片預設。".into(),
                        Ok(false) => "已取消切片設定。".into(),
                        Err(error) => format!("無法設定切片預設。{error}"),
                    };
                }
                Ok(Event::Status(note)) => self.status = note,
                Ok(Event::Done) => {
                    self.work = None;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.status = "轉檔工作已中斷。".into();
                    self.loading_preview = false;
                    self.work = None;
                }
            }
        }
    }

    fn toolbar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("toolbar")
            .frame(Frame::new().fill(PANEL).inner_margin(16))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.menu_button(RichText::new("PrintSample 選單").color(MINT).size(25.0).strong(), |ui| {
                        let enabled = self.work.is_none() && addin::available();
                        for (uninstall, label) in [(false, "安裝／更新 SOLIDWORKS 外掛"), (true, "移除 SOLIDWORKS 外掛")] {
                            if ui.add_enabled(enabled, Button::new(label)).clicked() {
                                ui.close_menu();
                                self.run_addin_setup(ctx, uninstall);
                            }
                        }
                    });
                    ui.separator();
                    ui.label(RichText::new("SLDPRT 批次轉檔").color(MUTED).size(15.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("＋  新增零件").on_hover_text("Ctrl + O").clicked() {
                            self.open_files();
                        }
                    });
                });
            });
    }

    fn file_list(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("queue").exact_width(267.0).resizable(false)
            .frame(Frame::new().fill(PANEL).inner_margin(14))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let mut all_checked = self.entries.iter().all(|entry| entry.checked);
                    let partial = !all_checked && self.entries.iter().any(|entry| entry.checked);
                    let checkbox = egui::Checkbox::without_text(&mut all_checked).indeterminate(partial);
                    if ui.add_enabled(!self.entries.is_empty(), checkbox).on_hover_text("勾選或取消勾選全部零件").changed() {
                        for entry in &mut self.entries {
                            entry.checked = all_checked;
                        }
                    }
                    ui.label(RichText::new("零件清單").size(17.0).strong());
                    ui.label(RichText::new(self.entries.len().to_string()).color(MUTED));
                });
                ui.separator();
                if self.entries.is_empty() {
                    ui.label(RichText::new("將 .SLDPRT 檔案拖曳到視窗，或按「新增零件」。").color(MUTED));
                    return;
                }
                let mut remove = None;
                let idle = self.work.is_none();
                ScrollArea::vertical().max_height((ui.available_height() - 48.0).max(50.0))
                    .show(ui, |ui| {
                        for (index, entry) in self.entries.iter_mut().enumerate() {
                            let mark = match &entry.output {
                                Some(report) if !report.errors.is_empty() => "!",
                                Some(report) if !report.warnings.is_empty() => "!",
                                Some(_) => "✓",
                                None => "·",
                            };
                            let text = format!("{mark}  {}", filename(&entry.source));
                            ui.horizontal(|ui| {
                                ui.add(egui::Checkbox::without_text(&mut entry.checked)).on_hover_text("加入批次匯出");
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.add_enabled(idle, Button::new("×").small()).on_hover_text("從清單移除").clicked() {
                                        remove = Some(index);
                                    }
                                    let button = Button::new(text).selected(index == self.selected)
                                        .truncate().min_size(Vec2::new(ui.available_width(), 32.0));
                                    if ui.add(button).on_hover_text(entry.source.display().to_string()).clicked() && index != self.selected {
                                        self.selected = index;
                                        self.viewport.reset();
                                        self.auto_preview_pending = true;
                                    }
                                });
                            });
                        }
                    });
                if let Some(index) = remove {
                    self.remove_entry(index);
                }
                if ui.add_enabled(self.work.is_none(), Button::new("清空清單")).clicked() {
                    self.entries.clear();
                    self.selected = 0;
                    self.preview = None;
                    self.viewport.reset();
                    self.auto_preview_pending = false;
                    self.status.clear();
                }
            });
    }

    fn controls(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("export").exact_width(275.0).resizable(false)
            .frame(Frame::new().fill(PANEL).inner_margin(14))
            .show(ctx, |ui| {
                ScrollArea::vertical().show(ui, |ui| {
                    let idle = self.work.is_none();
                    ui.add_enabled_ui(idle, |ui| {
                        ui.label(RichText::new("轉檔引擎").size(17.0).strong());
                        ui.horizontal(|ui| {
                            let previous = self.settings.use_freecad;
                            ui.selectable_value(&mut self.settings.use_freecad, false, "SOLIDWORKS");
                            ui.selectable_value(&mut self.settings.use_freecad, true, "FreeCAD");
                            if self.settings.use_freecad != previous {
                                self.settings_changed();
                            }
                        });
                        if self.settings.use_freecad {
                            if ui.button("選擇 FreeCAD 的 python.exe").clicked() {
                                if let Some(path) = rfd::FileDialog::new().add_filter("Python", &["exe"]).pick_file() {
                                    self.settings.python = path;
                                    self.settings_changed();
                                }
                            }
                            path_label(ui, self.settings.freecad_paths().0);
                            if ui.button("選擇外掛 sw2fc/convert.py").clicked() {
                                if let Some(path) = rfd::FileDialog::new().add_filter("Python", &["py"]).pick_file() {
                                    self.settings.plugin = path;
                                    self.settings_changed();
                                }
                            }
                            path_label(ui, self.settings.freecad_paths().1);
                        }
                        ui.add_space(9.0);
                        ui.separator();
                        ui.label(RichText::new("匯出格式").size(17.0).strong());
                        ui.horizontal(|ui| {
                            for format in [Format::ThreeMf, Format::Step, Format::Both] {
                                ui.selectable_value(&mut self.format, format, format.label());
                            }
                        });
                        let hint = match self.format {
                            Format::ThreeMf => "3D 列印網格，可用切片軟體開啟。",
                            Format::Step => "CAD 交換格式，保留曲面與實體幾何。",
                            Format::Both => "每個零件匯出 3MF 和 STEP。",
                        };
                        ui.label(RichText::new(hint).color(MUTED).size(13.0));
                        ui.add_space(8.0);
                        ui.label(RichText::new("輸出位置").strong());
                        ui.horizontal(|ui| {
                            if ui.button("選擇資料夾").clicked() {
                                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                    self.output = Some(folder);
                                }
                            }
                            if ui.button("來源旁").clicked() {
                                self.output = None;
                            }
                        });
                        if let Some(path) = &self.output {
                            path_label(ui, path);
                        } else {
                            ui.label(RichText::new("與各個來源檔相同的資料夾").color(MUTED).size(13.0));
                        }
                    });
                    ui.add_space(8.0);
                    let ready = idle && self.settings.ready() && !self.entries.is_empty();
                    let checked = self.entries.iter().filter(|entry| entry.checked).count();
                    let label = format!("匯出勾選 · {checked}");
                    let button = Button::new(RichText::new(label).color(BACKGROUND).strong())
                        .fill(MINT).min_size(Vec2::new(ui.available_width(), 36.0));
                    if ui.add_enabled(ready && checked > 0, button).clicked() {
                        self.start(ctx, Some(true));
                    }
                    if self.entries.len() > 1 && ui.add_enabled(ready, Button::new("只匯出目前零件")).clicked() {
                        self.start(ctx, Some(false));
                    }
                    ui.separator();
                    ui.label(RichText::new("OrcaSlicer").size(17.0).strong());
                    ui.add_enabled_ui(idle, |ui| {
                        ui.label("一鍵切片用列印板");
                        let previous = self.settings.plate;
                        let label = ORCA_PLATES.iter().find(|&&(key, _)| key == previous)
                            .map_or(ORCA_PLATES[0].1, |&(_, name)| name);
                        egui::ComboBox::from_id_salt("orca_plate").selected_text(label).show_ui(ui, |ui| {
                            for &(key, name) in ORCA_PLATES {
                                ui.selectable_value(&mut self.settings.plate, key, name);
                            }
                        });
                        if self.settings.plate != previous {
                            self.status = match self.settings.store() {
                                Ok(()) => "已儲存一鍵切片用的列印板。".into(),
                                Err(error) => format!("無法儲存列印板設定。{error}"),
                            };
                        }
                    });
                    if ui.add_enabled(ready, Button::new("在 OrcaSlicer 預覽")
                        .min_size(Vec2::new(ui.available_width(), 33.0)))
                        .on_hover_text("將目前零件的 3MF 開在 OrcaSlicer 的準備頁").clicked() {
                        self.start_orca(ctx, OrcaAction::Open);
                    }
                    if ui.add_enabled(ready, Button::new("一鍵切片並預覽")
                        .min_size(Vec2::new(ui.available_width(), 33.0))).clicked() {
                        self.start_orca(ctx, OrcaAction::Slice);
                    }
                    ui.horizontal(|ui| {
                        if ui.add_enabled(idle, Button::new("切片預設")).clicked() {
                            self.start_orca(ctx, OrcaAction::Presets);
                        }
                        if ui.add_enabled(idle, Button::new("選擇 OrcaSlicer")).clicked() {
                            self.choose_orca();
                        }
                    });
                    if let Some((done, total, _)) = self.progress.filter(|_| self.work.is_some() && !self.loading_preview) {
                        ui.add(egui::ProgressBar::new(done as f32 / total as f32).show_percentage());
                    }
                    if let Some(report) = self.entries.get(self.selected).and_then(|entry| entry.output.as_ref()) {
                        ui.separator();
                        for path in &report.outputs {
                            if ui.button(format!("✓  {}", filename(path))).on_hover_text(path.display().to_string()).clicked() {
                                if let Some(parent) = path.parent() {
                                    if let Err(error) = std::process::Command::new("explorer.exe").arg(parent).spawn() {
                                        self.status = format!("無法開啟輸出資料夾。{error}");
                                    }
                                }
                            }
                        }
                        for message in report.errors.iter().chain(&report.warnings) {
                            ui.label(RichText::new(message).color(AMBER).size(13.0));
                        }
                    }
                });
            });
    }

    fn center(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().frame(Frame::new().fill(BACKGROUND).inner_margin(16))
            .show(ctx, |ui| {
                let ready = !self.entries.is_empty() && self.work.is_none() && self.settings.ready();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("零件預覽").size(17.0).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled(ready, Button::new("重新整理")).clicked() {
                            self.start(ctx, None);
                        }
                    });
                });
                let selected = self.entries.get(self.selected);
                let preview = self.preview.as_ref().filter(|(path, _)| selected.is_some_and(|entry| entry.source == *path))
                    .map(|(_, report)| report);
                let mesh = preview.and_then(|report| report.mesh.as_ref());
                if let Some(entry) = selected {
                    ui.add(Label::new(RichText::new(filename(&entry.source)).color(MUTED)).truncate())
                        .on_hover_text(entry.source.display().to_string());
                }
                if let Some(mesh) = mesh {
                    let [x, y, z] = mesh.size;
                    ui.label(RichText::new(format!("外接尺寸約 {x:.2} × {y:.2} × {z:.2} mm  ·  {} 個三角形", mesh.count())).color(MINT));
                    if let Some(report) = preview {
                        ui.label(RichText::new(&report.configuration).color(MUTED).size(13.0));
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("左鍵旋轉 · 滾輪縮放 · 右鍵平移").color(MUTED).size(12.0));
                        if ui.small_button("重設視角").clicked() {
                            self.viewport.reset();
                        }
                    });
                }
                if let Some(report) = preview {
                    for warning in report.errors.iter().chain(&report.warnings).take(3) {
                        ui.add(Label::new(RichText::new(warning).color(AMBER).size(13.0)).truncate())
                            .on_hover_text(warning);
                    }
                }
                let empty = if self.loading_preview {
                    "正在讀取模型"
                } else if selected.is_none() {
                    "拖曳 .SLDPRT 檔案到視窗"
                } else if preview.is_some() && mesh.is_none() {
                    "無法顯示此零件"
                } else if !self.settings.ready() {
                    "設定轉檔引擎後會自動載入模型"
                } else {
                    "正在等待載入模型"
                };
                self.viewport.show(ui, mesh, empty, self.loading_preview);
            });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        if ctx.input(|input| input.modifiers.ctrl && input.key_pressed(egui::Key::O)) {
            self.open_files();
        }
        self.add(ctx.input(|input| input.raw.dropped_files.iter()
            .filter_map(|file| file.path.clone()).collect::<Vec<_>>()));
        self.toolbar(ctx);
        egui::TopBottomPanel::bottom("status").frame(Frame::new().fill(PANEL).inner_margin(9))
            .show(ctx, |ui| {
                ui.add(Label::new(RichText::new(if self.status.is_empty() {
                    "本機處理 · 既有匯出檔會保留"
                } else { &self.status }).color(MUTED).size(13.0)).truncate());
            });
        self.file_list(ctx);
        self.controls(ctx);
        if self.auto_preview_pending && self.work.is_none() && self.settings.ready() {
            self.auto_preview_pending = false;
            let selected = self.entries.get(self.selected);
            let already_loaded = self.preview.as_ref()
                .is_some_and(|(path, _)| selected.is_some_and(|entry| &entry.source == path));
            if !already_loaded {
                self.start(ctx, None);
            }
        }
        self.center(ctx);
        if ctx.input(|input| !input.raw.hovered_files.is_empty()) {
            ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("drop")))
                .rect_stroke(ctx.screen_rect().shrink(4.0), 8.0, Stroke::new(2.0_f32, MINT), egui::StrokeKind::Inside);
        }
    }
}

fn filename(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

fn path_label(ui: &mut egui::Ui, path: &Path) {
    if path.as_os_str().is_empty() {
        ui.label(RichText::new("尚未選擇").color(AMBER).size(12.0));
    } else {
        let full = path.display().to_string();
        ui.add(Label::new(RichText::new(&full).color(MUTED).size(12.0)).truncate()).on_hover_text(full);
    }
}
