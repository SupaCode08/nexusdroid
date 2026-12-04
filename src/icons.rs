use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};

#[derive(Clone, Copy)]
pub enum Icon {
    Plus,
    Refresh,
    Play,
    Stop,
    Settings,
    Back,
    Home,
    Recents,
    VolUp,
    VolDown,
    Camera,
    Fullscreen,
    Sidebar,
    Record,
    Rotate,
    Install,
    Folder,
    Power,
    Close,
}

/// Arc from angle `a0` to `a1` (screen space, radians) with an arrowhead at `a1`
/// pointing in the direction of travel.
fn arc_arrow(p: &egui::Painter, c: Pos2, rr: f32, a0: f32, a1: f32, st: Stroke) {
    let pts: Vec<Pos2> = (0..=24)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / 24.0;
            Pos2::new(c.x + a.cos() * rr, c.y + a.sin() * rr)
        })
        .collect();
    let tip = Pos2::new(c.x + a1.cos() * rr, c.y + a1.sin() * rr);
    p.add(egui::Shape::line(pts, st));
    let dir = (a1 - a0).signum();
    let fwd = Vec2::new(-a1.sin(), a1.cos()) * dir;
    let len = rr * 0.6;
    for rot in [0.65_f32, -0.65] {
        let (s, co) = rot.sin_cos();
        let back = Vec2::new(-fwd.x * co + fwd.y * s, -fwd.x * s - fwd.y * co);
        p.line_segment([tip, tip + back * len], st);
    }
}

pub fn draw_icon(p: &egui::Painter, c: Pos2, sz: f32, icon: Icon, color: Color32) {
    let r = sz * 0.5;
    let st = Stroke::new(1.6_f32, color);

    match icon {
        Icon::Plus => {
            p.line_segment([Pos2::new(c.x - r * 0.65, c.y), Pos2::new(c.x + r * 0.65, c.y)], st);
            p.line_segment([Pos2::new(c.x, c.y - r * 0.65), Pos2::new(c.x, c.y + r * 0.65)], st);
        }
        Icon::Refresh => {
            // Balanced 285° clockwise circular arrow with sharp arrowhead at top-right.
            let rr = r * 0.68;
            let a0 = 0.52_f32;
            let a1 = std::f32::consts::TAU - 0.62;
            arc_arrow(p, c, rr, a0, a1, st);
        }
        Icon::Rotate => {
            // Crisp screen frame (bottom-left) + separate 90° curved rotate arrow (top-right), zero overlap.
            let screen = Rect::from_min_max(
                Pos2::new(c.x - r * 0.80, c.y - r * 0.10),
                Pos2::new(c.x + r * 0.28, c.y + r * 0.78),
            );
            p.rect_stroke(screen, 2.0, st);
            // Tiny status dot inside screen to suggest orientation
            p.line_segment(
                [
                    Pos2::new(screen.min.x + 2.5, screen.center().y),
                    Pos2::new(screen.min.x + 2.5, screen.center().y + 0.1),
                ],
                Stroke::new(2.0_f32, color),
            );
            // Clean 90° curved arrow around top-right corner
            let ac = Pos2::new(c.x + r * 0.05, c.y + r * 0.05);
            let rr = r * 0.76;
            arc_arrow(p, ac, rr, -std::f32::consts::FRAC_PI_2 - 0.15, 0.12, st);
        }
        Icon::Play => {
            let pts = vec![
                Pos2::new(c.x - r * 0.42, c.y - r * 0.58),
                Pos2::new(c.x + r * 0.62, c.y),
                Pos2::new(c.x - r * 0.42, c.y + r * 0.58),
            ];
            p.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Stop => {
            let rect = Rect::from_center_size(c, Vec2::splat(sz * 0.62));
            p.rect_filled(rect, 2.0, color);
        }
        Icon::Settings => {
            // Authentic 8-tooth mechanical gear outline + inner axle circle.
            let teeth = 8usize;
            let r_in = r * 0.58;
            let r_out = r * 0.86;
            let step = std::f32::consts::TAU / teeth as f32;
            let mut pts = Vec::with_capacity(teeth * 4);
            for i in 0..teeth {
                let base = i as f32 * step;
                for (off, rad) in [
                    (0.08, r_in),
                    (0.22, r_out),
                    (0.56, r_out),
                    (0.70, r_in),
                ] {
                    let a = base + off * step;
                    pts.push(Pos2::new(c.x + a.cos() * rad, c.y + a.sin() * rad));
                }
            }
            p.add(egui::Shape::closed_line(pts, Stroke::new(1.4_f32, color)));
            p.circle_stroke(c, r * 0.28, st);
        }
        Icon::Back => {
            let pts = vec![
                Pos2::new(c.x + r * 0.45, c.y - r * 0.58),
                Pos2::new(c.x - r * 0.55, c.y),
                Pos2::new(c.x + r * 0.45, c.y + r * 0.58),
            ];
            p.add(egui::Shape::closed_line(pts, st));
        }
        Icon::Home => {
            p.circle_stroke(c, r * 0.60, st);
        }
        Icon::Recents => {
            let rect = Rect::from_center_size(c, Vec2::splat(sz * 0.72));
            p.rect_stroke(rect, 2.5, st);
        }
        Icon::VolUp => {
            let cone = vec![
                Pos2::new(c.x - r * 0.75, c.y - r * 0.28),
                Pos2::new(c.x - r * 0.35, c.y - r * 0.28),
                Pos2::new(c.x + r * 0.1, c.y - r * 0.65),
                Pos2::new(c.x + r * 0.1, c.y + r * 0.65),
                Pos2::new(c.x - r * 0.35, c.y + r * 0.28),
                Pos2::new(c.x - r * 0.75, c.y + r * 0.28),
            ];
            p.add(egui::Shape::closed_line(cone, st));
            // + sign on right
            let px = c.x + r * 0.55;
            p.line_segment([Pos2::new(px - 2.8, c.y), Pos2::new(px + 2.8, c.y)], st);
            p.line_segment([Pos2::new(px, c.y - 2.8), Pos2::new(px, c.y + 2.8)], st);
        }
        Icon::VolDown => {
            let cone = vec![
                Pos2::new(c.x - r * 0.75, c.y - r * 0.28),
                Pos2::new(c.x - r * 0.35, c.y - r * 0.28),
                Pos2::new(c.x + r * 0.1, c.y - r * 0.65),
                Pos2::new(c.x + r * 0.1, c.y + r * 0.65),
                Pos2::new(c.x - r * 0.35, c.y + r * 0.28),
                Pos2::new(c.x - r * 0.75, c.y + r * 0.28),
            ];
            p.add(egui::Shape::closed_line(cone, st));
            let px = c.x + r * 0.55;
            p.line_segment([Pos2::new(px - 2.8, c.y), Pos2::new(px + 2.8, c.y)], st);
        }
        Icon::Camera => {
            let body = Rect::from_center_size(Pos2::new(c.x, c.y + r * 0.1), Vec2::new(sz * 0.92, sz * 0.62));
            p.rect_stroke(body, 2.2, st);
            let top = Rect::from_center_size(Pos2::new(c.x, c.y - r * 0.42), Vec2::new(sz * 0.36, sz * 0.2));
            p.rect_stroke(top, 1.0, st);
            p.circle_stroke(Pos2::new(c.x, c.y + r * 0.1), r * 0.26, st);
        }
        Icon::Fullscreen => {
            let d = r * 0.72;
            let k = r * 0.36;
            // Top-left
            p.line_segment([Pos2::new(c.x - d, c.y - d + k), Pos2::new(c.x - d, c.y - d)], st);
            p.line_segment([Pos2::new(c.x - d, c.y - d), Pos2::new(c.x - d + k, c.y - d)], st);
            // Top-right
            p.line_segment([Pos2::new(c.x + d - k, c.y - d), Pos2::new(c.x + d, c.y - d)], st);
            p.line_segment([Pos2::new(c.x + d, c.y - d), Pos2::new(c.x + d, c.y - d + k)], st);
            // Bottom-left
            p.line_segment([Pos2::new(c.x - d, c.y + d - k), Pos2::new(c.x - d, c.y + d)], st);
            p.line_segment([Pos2::new(c.x - d, c.y + d), Pos2::new(c.x - d + k, c.y + d)], st);
            // Bottom-right
            p.line_segment([Pos2::new(c.x + d - k, c.y + d), Pos2::new(c.x + d, c.y + d)], st);
            p.line_segment([Pos2::new(c.x + d, c.y + d), Pos2::new(c.x + d, c.y + d - k)], st);
        }
        Icon::Sidebar => {
            let outer = Rect::from_center_size(c, Vec2::new(sz * 0.9, sz * 0.76));
            p.rect_stroke(outer, 2.0, st);
            let x = outer.max.x - sz * 0.3;
            p.line_segment([Pos2::new(x, outer.min.y), Pos2::new(x, outer.max.y)], st);
        }
        Icon::Record => {
            p.circle_stroke(c, r * 0.72, st);
            p.circle_filled(c, r * 0.36, color);
        }
        Icon::Install => {
            p.line_segment([Pos2::new(c.x, c.y - r * 0.75), Pos2::new(c.x, c.y + r * 0.25)], st);
            p.line_segment([Pos2::new(c.x - r * 0.4, c.y - r * 0.15), Pos2::new(c.x, c.y + r * 0.25)], st);
            p.line_segment([Pos2::new(c.x + r * 0.4, c.y - r * 0.15), Pos2::new(c.x, c.y + r * 0.25)], st);
            p.line_segment([Pos2::new(c.x - r * 0.75, c.y + r * 0.7), Pos2::new(c.x + r * 0.75, c.y + r * 0.7)], st);
        }
        Icon::Folder => {
            let pts = vec![
                Pos2::new(c.x - r * 0.8, c.y - r * 0.55),
                Pos2::new(c.x - r * 0.25, c.y - r * 0.55),
                Pos2::new(c.x - r * 0.05, c.y - r * 0.32),
                Pos2::new(c.x + r * 0.8, c.y - r * 0.32),
                Pos2::new(c.x + r * 0.8, c.y + r * 0.6),
                Pos2::new(c.x - r * 0.8, c.y + r * 0.6),
            ];
            p.add(egui::Shape::closed_line(pts, st));
        }
        Icon::Power => {
            let rr = r * 0.66;
            let pts: Vec<Pos2> = (0..=20)
                .map(|i| {
                    // Open at the top: from 12 o'clock + 0.55 rad all the way round to - 0.55 rad.
                    let a = -std::f32::consts::FRAC_PI_2 + 0.55 + (i as f32 / 20.0) * (std::f32::consts::TAU - 1.1);
                    Pos2::new(c.x + a.cos() * rr, c.y + a.sin() * rr)
                })
                .collect();
            p.add(egui::Shape::line(pts, st));
            p.line_segment([Pos2::new(c.x, c.y - r * 0.85), Pos2::new(c.x, c.y - r * 0.1)], st);
        }
        Icon::Close => {
            let d = r * 0.45;
            p.line_segment([Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)], st);
            p.line_segment([Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)], st);
        }
    }
}
