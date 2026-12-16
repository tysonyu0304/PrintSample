use eframe::egui::{self, Color32, ColorImage, Pos2, Rect, Stroke, TextureHandle, TextureOptions, Vec2};
use std::{fs, path::Path};

type Point = [f32; 3];
const MAX_MESH_BYTES: u64 = 36_000_000;

pub struct Mesh {
    triangles: Vec<[Point; 3]>,
    pub size: Point,
}

impl Mesh {
    pub fn read(path: &Path) -> Result<Self, String> {
        let read_error = |e| format!("無法讀取預覽資料。{e}");
        let length = fs::metadata(path).map_err(read_error)?.len();
        if length == 0 || length > MAX_MESH_BYTES || length % 36 != 0 {
            return Err("預覽網格大小無效。".into());
        }
        let bytes = fs::read(path).map_err(read_error)?;
        let mut low = [f32::INFINITY; 3];
        let mut high = [f32::NEG_INFINITY; 3];
        let mut triangles = Vec::with_capacity(bytes.len() / 36);
        for triangle in bytes.chunks_exact(36) {
            let mut points = [[0.0; 3]; 3];
            for (vertex, point) in triangle.chunks_exact(12).zip(&mut points) {
                for (axis, raw) in vertex.chunks_exact(4).enumerate() {
                    let value = f32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
                    if !value.is_finite() {
                        return Err("預覽網格含有無效座標。".into());
                    }
                    point[axis] = value;
                    low[axis] = low[axis].min(value);
                    high[axis] = high[axis].max(value);
                }
            }
            triangles.push(points);
        }
        let size = std::array::from_fn(|axis| high[axis] - low[axis]);
        let span = size.into_iter().fold(0.0, f32::max);
        if span <= 0.0 || !span.is_finite() {
            return Err("零件沒有可預覽的尺寸。".into());
        }
        let center: Point = std::array::from_fn(|axis| low[axis] + size[axis] * 0.5);
        for point in triangles.iter_mut().flatten() {
            for axis in 0..3 {
                point[axis] = (point[axis] - center[axis]) / span;
            }
        }
        Ok(Self { triangles, size })
    }

    pub fn count(&self) -> usize {
        self.triangles.len()
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Camera {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    pan: Vec2,
}

impl Default for Camera {
    fn default() -> Self {
        Self { yaw: -0.68, pitch: 0.53, zoom: 1.0, pan: Vec2::ZERO }
    }
}

struct Projection {
    yaw: (f32, f32),
    pitch: (f32, f32),
}

impl Projection {
    fn new(camera: Camera) -> Self {
        Self { yaw: camera.yaw.sin_cos(), pitch: camera.pitch.sin_cos() }
    }

    fn rotate(&self, [x, y, z]: Point) -> Point {
        let (sy, cy) = self.yaw;
        let (sp, cp) = self.pitch;
        let depth = -sy * x + cy * z;
        [cy * x + sy * z, cp * y - sp * depth, sp * y + cp * depth]
    }
}

#[derive(Default)]
pub struct Viewport {
    camera: Camera,
    texture: Option<TextureHandle>,
    previous_frame: Option<(Camera, usize, usize)>,
}

impl Viewport {
    pub fn reset(&mut self) {
        self.camera = Camera::default();
        self.previous_frame = None;
        self.texture = None;
    }

    pub fn show(&mut self, ui: &mut egui::Ui, mesh: Option<&Mesh>, message: &str, busy: bool) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), egui::Sense::drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 10.0, Color32::from_rgb(13, 23, 32));
        draw_grid(&painter, rect, self.camera.pan);

        if let Some(mesh) = mesh {
            let delta = response.drag_delta();
            if response.dragged_by(egui::PointerButton::Primary) {
                self.camera.yaw = (self.camera.yaw + delta.x * 0.012).rem_euclid(std::f32::consts::TAU);
                self.camera.pitch = (self.camera.pitch + delta.y * 0.012).clamp(-1.56, 1.56);
            }
            if response.dragged_by(egui::PointerButton::Middle) ||
                response.dragged_by(egui::PointerButton::Secondary) {
                self.camera.pan += delta;
            }
            if response.hovered() {
                let scroll = ui.input(|input| input.smooth_scroll_delta.y);
                self.camera.zoom = (self.camera.zoom * (scroll * 0.005).exp()).clamp(0.2, 12.0);
            }

            let render_scale = (1150.0 / rect.width().max(rect.height())).min(ui.ctx().pixels_per_point());
            let width = (rect.width() * render_scale).ceil().max(1.0) as usize;
            let height = (rect.height() * render_scale).ceil().max(1.0) as usize;
            let frame = (self.camera, width, height);
            if self.previous_frame != Some(frame) {
                let image = render(mesh, self.camera, width, height, render_scale);
                if let Some(texture) = self.texture.as_mut() {
                    texture.set(image, TextureOptions::LINEAR);
                } else {
                    self.texture = Some(ui.ctx().load_texture("part", image, TextureOptions::LINEAR));
                }
                self.previous_frame = Some(frame);
            }
            if let Some(texture) = &self.texture {
                painter.image(texture.id(), rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
            }
            draw_axes(&painter, rect, self.camera);
        } else {
            let center = rect.center();
            let icon = center - Vec2::new(0.0, 39.0);
            if busy {
                let spinner = egui::Spinner::new().size(28.0).color(Color32::from_rgb(86, 215, 191));
                ui.put(Rect::from_center_size(icon, Vec2::splat(29.0)), spinner);
            } else {
                draw_cube(&painter, icon);
            }
            painter.text(center + Vec2::new(0.0, 13.0), egui::Align2::CENTER_CENTER,
                message, egui::FontId::proportional(17.0), Color32::from_rgb(209, 226, 233));
        }
    }
}

fn draw_grid(painter: &egui::Painter, rect: Rect, pan: Vec2) {
    let spacing = 27.0;
    let offset = Vec2::new(pan.x.rem_euclid(spacing), pan.y.rem_euclid(spacing));
    for row in 0..=(rect.height() / spacing) as usize {
        for column in 0..=(rect.width() / spacing) as usize {
            painter.circle_filled(
                rect.min + Vec2::new(column as f32 * spacing, row as f32 * spacing) + offset,
                0.8, Color32::from_rgb(33, 53, 63));
        }
    }
}

fn draw_cube(painter: &egui::Painter, center: Pos2) {
    let p = |x, y| center + Vec2::new(x, y);
    let edge = Stroke::new(1.5_f32, Color32::from_rgb(83, 174, 164));
    for chain in [
        vec![p(0.0, -25.0), p(22.0, -12.0), p(22.0, 13.0), p(0.0, 26.0),
            p(-22.0, 13.0), p(-22.0, -12.0), p(0.0, -25.0)],
        vec![p(-22.0, -12.0), p(0.0, 1.0), p(22.0, -12.0)],
        vec![p(0.0, 1.0), p(0.0, 26.0)],
    ] {
        painter.add(egui::Shape::line(chain, edge));
    }
}

fn draw_axes(painter: &egui::Painter, rect: Rect, camera: Camera) {
    let projection = Projection::new(camera);
    let origin = rect.left_bottom() + Vec2::new(45.0, -45.0);
    for (axis, label, color) in [
        ([1.0, 0.0, 0.0], "X", Color32::from_rgb(255, 133, 126)),
        ([0.0, 1.0, 0.0], "Y", Color32::from_rgb(134, 222, 159)),
        ([0.0, 0.0, 1.0], "Z", Color32::from_rgb(106, 181, 255)),
    ] {
        let [x, y, _] = projection.rotate(axis);
        let direction = Vec2::new(x, -y);
        painter.line_segment([origin, origin + direction * 22.0], Stroke::new(1.5_f32, color));
        painter.text(origin + direction * 32.0, egui::Align2::CENTER_CENTER, label,
            egui::FontId::monospace(11.0), color);
    }
}

fn edge(a: Point, b: Point, x: f32, y: f32) -> f32 {
    (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])
}

fn render(mesh: &Mesh, camera: Camera, width: usize, height: usize, density: f32) -> ColorImage {
    let mut pixels = vec![Color32::TRANSPARENT; width * height];
    let mut depth = vec![f32::NEG_INFINITY; width * height];
    let projection = Projection::new(camera);
    let scale = width.min(height) as f32 * camera.zoom * 0.60;
    let origin = Vec2::new(width as f32 * 0.5, height as f32 * 0.5) + camera.pan * density;
    for triangle in &mesh.triangles {
        let view = triangle.map(|point| projection.rotate(point));
        let mut points = view.map(|[x, y, z]| [origin.x + x * scale, origin.y - y * scale, z]);
        let mut area = edge(points[0], points[1], points[2][0], points[2][1]);
        if area.abs() < 0.01 {
            continue;
        }
        if area < 0.0 {
            points.swap(1, 2);
            area = -area;
        }
        let bounds = |axis: usize, limit: usize| {
            let [a, b, c] = points.map(|point| point[axis]);
            a.min(b).min(c).floor().clamp(0.0, limit as f32) as usize
                ..a.max(b).max(c).ceil().clamp(0.0, limit as f32) as usize
        };
        let cols = bounds(0, width);
        let rows = bounds(1, height);
        if cols.is_empty() || rows.is_empty() {
            continue;
        }
        let color = shade(view);
        let [a, b, c] = points;
        let inverse = area.recip();
        for y in rows {
            for x in cols.clone() {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let weights = [edge(b, c, px, py), edge(c, a, px, py), edge(a, b, px, py)];
                if weights.iter().any(|weight| *weight < 0.0) {
                    continue;
                }
                let z = (weights[0] * a[2] + weights[1] * b[2] + weights[2] * c[2]) * inverse;
                let index = y * width + x;
                if z > depth[index] {
                    depth[index] = z;
                    pixels[index] = color;
                }
            }
        }
    }
    ColorImage { size: [width, height], pixels }
}

fn shade([a, b, c]: [Point; 3]) -> Color32 {
    let [x, y, z]: Point = std::array::from_fn(|axis| b[axis] - a[axis]);
    let [u, v, w]: Point = std::array::from_fn(|axis| c[axis] - a[axis]);
    let [nx, ny, nz] = [y * w - z * v, z * u - x * w, x * v - y * u];
    let len = (nx * nx + ny * ny + nz * nz).sqrt().max(f32::MIN_POSITIVE);
    let front = if nz >= 0.0 { 1.0 } else { -1.0 };
    let lit = ((-0.38 * nx + 0.55 * ny + 0.74 * nz) * front / len).clamp(0.0, 1.0);
    Color32::from_rgb((38.0 + 106.0 * lit) as u8,
        (108.0 + 113.0 * lit) as u8, (117.0 + 109.0 * lit) as u8)
}
