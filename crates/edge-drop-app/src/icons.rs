//! Minimal line icons drawn with the painter (no icon font dependency).

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};

use crate::theme::rrect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Search,
    Gear,
    Close,
    Copy,
    Check,
    Pin,
    PinFill,
    Trash,
    Pencil,
    Link,
    Image,
    Files,
    Palette,
    Clock,
    TypeText,
    Smile,
    ChevronDown,
    ChevronRight,
    ChevronLeft,
    External,
    Download,
    Folder,
    Play,
    ArrowUp,
    Sparkle,
    Logo,
    Info,
    Eye,
    Power,
    Globe,
    Sliders,
}

pub fn draw(painter: &Painter, icon: Icon, rect: Rect, color: Color32, weight: f32) {
    let side = rect.width().min(rect.height());
    let scale = side / 24.0;
    let origin = rect.center() - Vec2::splat(side / 2.0);
    let p = |x: f32, y: f32| Pos2::new(origin.x + x * scale, origin.y + y * scale);
    let stroke = Stroke::new((weight * scale).max(1.1), color);
    let line = |points: &[(f32, f32)]| {
        let pts: Vec<Pos2> = points.iter().map(|(x, y)| p(*x, *y)).collect();
        painter.add(Shape::line(pts, stroke));
    };
    let seg = |x1: f32, y1: f32, x2: f32, y2: f32| {
        painter.line_segment([p(x1, y1), p(x2, y2)], stroke);
    };
    let circle = |cx: f32, cy: f32, r: f32| {
        painter.circle_stroke(p(cx, cy), r * scale, stroke);
    };
    let dot = |cx: f32, cy: f32, r: f32| {
        painter.circle_filled(p(cx, cy), r * scale, color);
    };
    let box_outline = |x: f32, y: f32, w: f32, h: f32, r: f32| {
        let rect = Rect::from_min_max(p(x, y), p(x + w, y + h));
        painter.rect_stroke(rect, rrect(rect, r * scale), stroke, StrokeKind::Middle);
    };
    let arc = |cx: f32, cy: f32, r: f32, a0: f32, a1: f32, steps: usize| {
        let mut pts = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let a = a0 + (a1 - a0) * t;
            pts.push(p(cx + a.cos() * r, cy + a.sin() * r));
        }
        painter.add(Shape::line(pts, stroke));
    };

    match icon {
        Icon::Search => {
            circle(10.5, 10.5, 6.5);
            seg(15.5, 15.5, 20.5, 20.5);
        }
        Icon::Gear => {
            circle(12.0, 12.0, 3.2);
            circle(12.0, 12.0, 6.6);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let (s, c) = a.sin_cos();
                seg(
                    12.0 + c * 6.6,
                    12.0 + s * 6.6,
                    12.0 + c * 8.6,
                    12.0 + s * 8.6,
                );
            }
        }
        Icon::Close => {
            seg(6.0, 6.0, 18.0, 18.0);
            seg(18.0, 6.0, 6.0, 18.0);
        }
        Icon::Copy => {
            box_outline(8.5, 8.5, 11.5, 11.5, 2.6);
            line(&[(15.0, 5.5), (17.0, 5.5), (18.5, 7.0), (18.5, 15.5)]);
            line(&[(5.5, 8.5), (5.5, 18.0), (7.0, 19.5), (15.0, 19.5)]);
        }
        Icon::Check => {
            line(&[(5.0, 12.5), (10.0, 17.5), (19.5, 7.0)]);
        }
        Icon::Pin => {
            line(&[(9.0, 4.5), (15.0, 4.5)]);
            line(&[
                (10.0, 4.5),
                (10.0, 10.0),
                (7.5, 13.5),
                (16.5, 13.5),
                (14.0, 10.0),
                (14.0, 4.5),
            ]);
            seg(12.0, 13.5, 12.0, 20.0);
        }
        Icon::PinFill => {
            let pts = vec![
                p(9.0, 4.0),
                p(15.0, 4.0),
                p(15.0, 5.5),
                p(14.0, 6.0),
                p(14.0, 10.0),
                p(16.5, 13.5),
                p(12.6, 13.5),
                p(12.6, 20.5),
                p(11.4, 20.5),
                p(11.4, 13.5),
                p(7.5, 13.5),
                p(10.0, 10.0),
                p(10.0, 6.0),
                p(9.0, 5.5),
            ];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Trash => {
            seg(4.5, 7.0, 19.5, 7.0);
            line(&[(9.5, 7.0), (10.2, 4.5), (13.8, 4.5), (14.5, 7.0)]);
            line(&[(6.5, 7.0), (7.4, 19.5), (16.6, 19.5), (17.5, 7.0)]);
            seg(10.0, 10.5, 10.3, 16.5);
            seg(14.0, 10.5, 13.7, 16.5);
        }
        Icon::Pencil => {
            line(&[
                (4.5, 19.5),
                (5.5, 15.5),
                (16.0, 5.0),
                (19.0, 8.0),
                (8.5, 18.5),
                (4.5, 19.5),
            ]);
            seg(14.0, 7.0, 17.0, 10.0);
        }
        Icon::Link => {
            arc(8.0, 16.0, 3.4, -0.25, std::f32::consts::PI + 0.25, 12);
            arc(
                16.0,
                8.0,
                3.4,
                std::f32::consts::PI - 0.25,
                2.0 * std::f32::consts::PI + 0.25,
                12,
            );
            seg(9.5, 14.5, 14.5, 9.5);
        }
        Icon::Image => {
            box_outline(4.0, 5.0, 16.0, 14.0, 2.6);
            dot(8.8, 9.5, 1.4);
            line(&[
                (5.0, 17.0),
                (10.0, 12.5),
                (13.0, 15.0),
                (16.0, 12.0),
                (19.5, 16.0),
            ]);
        }
        Icon::Files => {
            line(&[
                (8.0, 4.0),
                (14.5, 4.0),
                (18.0, 7.5),
                (18.0, 17.0),
                (8.0, 17.0),
                (8.0, 4.0),
            ]);
            line(&[(6.0, 7.0), (6.0, 20.0), (15.0, 20.0)]);
            line(&[(14.0, 4.5), (14.0, 8.0), (17.5, 8.0)]);
        }
        Icon::Palette => {
            circle(12.0, 12.0, 8.0);
            dot(8.5, 10.0, 1.3);
            dot(12.0, 7.8, 1.3);
            dot(15.5, 10.0, 1.3);
            dot(11.5, 14.8, 1.3);
        }
        Icon::Clock => {
            circle(12.0, 12.0, 8.0);
            line(&[(12.0, 7.5), (12.0, 12.0), (15.5, 14.0)]);
        }
        Icon::TypeText => {
            seg(5.5, 6.0, 18.5, 6.0);
            seg(12.0, 6.0, 12.0, 18.5);
            seg(9.0, 18.5, 15.0, 18.5);
        }
        Icon::Smile => {
            circle(12.0, 12.0, 8.2);
            dot(9.0, 10.0, 1.15);
            dot(15.0, 10.0, 1.15);
            arc(12.0, 12.2, 4.6, 0.35, std::f32::consts::PI - 0.35, 10);
        }
        Icon::ChevronDown => line(&[(6.5, 9.5), (12.0, 15.0), (17.5, 9.5)]),
        Icon::ChevronRight => line(&[(9.5, 6.5), (15.0, 12.0), (9.5, 17.5)]),
        Icon::ChevronLeft => line(&[(14.5, 6.5), (9.0, 12.0), (14.5, 17.5)]),
        Icon::External => {
            line(&[(13.0, 5.0), (19.0, 5.0), (19.0, 11.0)]);
            seg(19.0, 5.0, 11.0, 13.0);
            line(&[
                (17.0, 13.5),
                (17.0, 17.5),
                (15.5, 19.0),
                (6.5, 19.0),
                (5.0, 17.5),
                (5.0, 8.5),
                (6.5, 7.0),
                (10.5, 7.0),
            ]);
        }
        Icon::Download => {
            seg(12.0, 4.0, 12.0, 15.0);
            line(&[(7.5, 10.5), (12.0, 15.0), (16.5, 10.5)]);
            line(&[
                (4.5, 16.5),
                (4.5, 19.0),
                (6.0, 20.0),
                (18.0, 20.0),
                (19.5, 19.0),
                (19.5, 16.5),
            ]);
        }
        Icon::Folder => {
            line(&[
                (4.0, 6.5),
                (9.5, 6.5),
                (11.5, 9.0),
                (20.0, 9.0),
                (20.0, 18.0),
                (4.0, 18.0),
                (4.0, 6.5),
            ]);
        }
        Icon::Play => {
            let pts = vec![p(8.0, 5.5), p(18.5, 12.0), p(8.0, 18.5)];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::ArrowUp => {
            seg(12.0, 19.0, 12.0, 5.5);
            line(&[(6.5, 11.0), (12.0, 5.5), (17.5, 11.0)]);
        }
        Icon::Sparkle => {
            let pts = vec![
                p(12.0, 3.5),
                p(14.2, 9.8),
                p(20.5, 12.0),
                p(14.2, 14.2),
                p(12.0, 20.5),
                p(9.8, 14.2),
                p(3.5, 12.0),
                p(9.8, 9.8),
            ];
            painter.add(Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        Icon::Logo => {
            let outer = Rect::from_min_max(p(5.0, 4.0), p(19.0, 20.0));
            painter.rect_stroke(outer, rrect(outer, 5.0 * scale), stroke, StrokeKind::Middle);
            seg(9.5, 9.0, 15.0, 9.0);
            seg(9.5, 12.0, 13.5, 12.0);
            seg(9.5, 15.0, 15.0, 15.0);
            seg(9.5, 9.0, 9.5, 15.0);
        }
        Icon::Info => {
            circle(12.0, 12.0, 8.2);
            dot(12.0, 8.0, 1.15);
            seg(12.0, 11.0, 12.0, 16.5);
        }
        Icon::Eye => {
            line(&[
                (3.5, 12.0),
                (7.0, 7.5),
                (12.0, 6.0),
                (17.0, 7.5),
                (20.5, 12.0),
                (17.0, 16.5),
                (12.0, 18.0),
                (7.0, 16.5),
                (3.5, 12.0),
            ]);
            circle(12.0, 12.0, 3.0);
        }
        Icon::Power => {
            arc(
                12.0,
                13.0,
                6.5,
                -std::f32::consts::FRAC_PI_2 + 0.6,
                1.5 * std::f32::consts::PI - 0.6,
                16,
            );
            seg(12.0, 4.0, 12.0, 12.0);
        }
        Icon::Globe => {
            circle(12.0, 12.0, 8.2);
            seg(3.8, 12.0, 20.2, 12.0);
            line(&[
                (12.0, 3.8),
                (15.0, 7.5),
                (15.6, 12.0),
                (15.0, 16.5),
                (12.0, 20.2),
            ]);
            line(&[
                (12.0, 3.8),
                (9.0, 7.5),
                (8.4, 12.0),
                (9.0, 16.5),
                (12.0, 20.2),
            ]);
        }
        Icon::Sliders => {
            seg(5.0, 7.5, 19.0, 7.5);
            seg(5.0, 12.0, 19.0, 12.0);
            seg(5.0, 16.5, 19.0, 16.5);
            dot(9.0, 7.5, 2.0);
            dot(15.0, 12.0, 2.0);
            dot(10.5, 16.5, 2.0);
        }
    }
}
