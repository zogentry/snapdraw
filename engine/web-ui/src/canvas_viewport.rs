//! Direct Canvas2D drawing viewport owned by Rust/WASM (zero Konva).
//! Manages an HTML5 `<canvas>` with HiDPI sizing, pan/zoom camera transforms,
//! pointer/wheel event dispatch in both screen and world coordinates, and
//! single-pass Canvas2D painting for bonds, atom labels, selection highlights,
//! marquee/lasso overlays, hover ghosts, reaction arrows, and text annotations.

use crate::atom_label::{
    compute_anchored_layout_with, compute_styled_bond_strokes, compute_wedge_or_hash_endpoints,
    partition_bond_cycle_strokes, rect_ray_clearance as shared_rect_ray_clearance,
    AnchoredLabelMetrics, BondGeometrySpec, LabelRunKind, LABEL_PAD_X, LABEL_PAD_Y,
    SUBSCRIPT_FONT_RATIO, SUPERSCRIPT_FONT_RATIO,
};
use crate::dom_listener::Listener;
use js_sys::{Array, Function};
use snapdraw_bond_geometry::{BondKind, BondStyle};
use std::cell::Cell;
use std::rc::Rc;
use wasm_bindgen::{prelude::*, JsCast};
use web_sys::{
    CanvasRenderingContext2d, Element, Event, HtmlCanvasElement, PointerEvent, WheelEvent,
};

const MIN_SCALE: f64 = 0.1;
const MAX_SCALE: f64 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Camera {
    tx: f64,
    ty: f64,
    scale: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            tx: 0.0,
            ty: 0.0,
            scale: 1.0,
        }
    }
}

impl Camera {
    fn clamp_scale(scale: f64) -> f64 {
        if !scale.is_finite() || scale <= 0.0 {
            1.0
        } else {
            scale.clamp(MIN_SCALE, MAX_SCALE)
        }
    }

    fn screen_to_world(self, sx: f64, sy: f64) -> (f64, f64) {
        ((sx - self.tx) / self.scale, (sy - self.ty) / self.scale)
    }

    fn world_to_screen(self, wx: f64, wy: f64) -> (f64, f64) {
        (wx * self.scale + self.tx, wy * self.scale + self.ty)
    }

    fn zoom_at(&mut self, sx: f64, sy: f64, factor: f64) {
        if !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let next = Self::clamp_scale(self.scale * factor);
        let (wx, wy) = self.screen_to_world(sx, sy);
        self.scale = next;
        self.tx = sx - wx * next;
        self.ty = sy - wy * next;
    }

    fn pan_by(&mut self, dx: f64, dy: f64) {
        if dx.is_finite() && dy.is_finite() {
            self.tx += dx;
            self.ty += dy;
        }
    }
}

#[wasm_bindgen]
pub struct CanvasViewport {
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
    camera: Rc<Cell<Camera>>,
    css_width: f64,
    css_height: f64,
    dpr: f64,
    _listeners: Vec<Listener>,
}

#[wasm_bindgen]
impl CanvasViewport {
    #[wasm_bindgen(constructor)]
    pub fn new(
        mount: &Element,
        on_pointer: Function,
        on_wheel: Function,
    ) -> Result<CanvasViewport, JsValue> {
        let doc = mount
            .owner_document()
            .ok_or_else(|| JsValue::from_str("CanvasViewport mount has no ownerDocument"))?;
        let canvas: HtmlCanvasElement = doc.create_element("canvas")?.dyn_into()?;
        canvas.set_attribute("data-rust-viewport", "true")?;
        canvas.set_attribute("tabindex", "-1")?;
        canvas.set_attribute(
            "style",
            "width: 100%; height: 100%; display: block; touch-action: none; user-select: none; outline: none;",
        )?;
        let ctx: CanvasRenderingContext2d = canvas
            .get_context("2d")?
            .ok_or_else(|| JsValue::from_str("Canvas2D context unavailable"))?
            .dyn_into()?;
        mount.append_child(&canvas)?;

        let camera = Rc::new(Cell::new(Camera::default()));
        let target: web_sys::EventTarget = canvas.clone().into();
        let mut listeners = Vec::with_capacity(6);

        for kind in ["pointerdown", "pointermove", "pointerup", "pointercancel"] {
            let cb = on_pointer.clone();
            let cam = camera.clone();
            let c = canvas.clone();
            listeners.push(Listener::attach(&target, kind, move |event: Event| {
                let Ok(pe) = event.dyn_into::<PointerEvent>() else {
                    return Ok(());
                };
                if kind == "pointerdown" {
                    let _ = c.focus();
                    let _ = c.set_pointer_capture(pe.pointer_id());
                } else if (kind == "pointerup" || kind == "pointercancel")
                    && c.has_pointer_capture(pe.pointer_id())
                {
                    let _ = c.release_pointer_capture(pe.pointer_id());
                }
                let rect = c.get_bounding_client_rect();
                let sx = pe.client_x() as f64 - rect.left();
                let sy = pe.client_y() as f64 - rect.top();
                let (wx, wy) = cam.get().screen_to_world(sx, sy);
                let mods = u32::from(pe.shift_key())
                    | (u32::from(pe.ctrl_key() || pe.meta_key()) << 1)
                    | (u32::from(pe.alt_key()) << 2);
                let args = Array::new();
                args.push(&JsValue::from_str(kind));
                args.push(&JsValue::from_f64(sx));
                args.push(&JsValue::from_f64(sy));
                args.push(&JsValue::from_f64(wx));
                args.push(&JsValue::from_f64(wy));
                args.push(&JsValue::from_f64(pe.button() as f64));
                args.push(&JsValue::from_f64(f64::from(mods)));
                cb.apply(&JsValue::UNDEFINED, &args)?;
                Ok(())
            })?);
        }

        {
            let cb = on_pointer;
            listeners.push(Listener::attach(
                &target,
                "mouseleave",
                move |_event: Event| {
                    let args = Array::new();
                    args.push(&JsValue::from_str("mouseleave"));
                    args.push(&JsValue::from_f64(0.0));
                    args.push(&JsValue::from_f64(0.0));
                    args.push(&JsValue::from_f64(0.0));
                    args.push(&JsValue::from_f64(0.0));
                    args.push(&JsValue::from_f64(0.0));
                    args.push(&JsValue::from_f64(0.0));
                    cb.apply(&JsValue::UNDEFINED, &args)?;
                    Ok(())
                },
            )?);
        }

        {
            let cb = on_wheel;
            let c = canvas.clone();
            listeners.push(Listener::attach(&target, "wheel", move |event: Event| {
                let Ok(we) = event.dyn_into::<WheelEvent>() else {
                    return Ok(());
                };
                we.prevent_default();
                let rect = c.get_bounding_client_rect();
                let sx = we.client_x() as f64 - rect.left();
                let sy = we.client_y() as f64 - rect.top();
                let args = Array::new();
                args.push(&JsValue::from_f64(sx));
                args.push(&JsValue::from_f64(sy));
                args.push(&JsValue::from_f64(we.delta_x()));
                args.push(&JsValue::from_f64(we.delta_y()));
                args.push(&JsValue::from_bool(we.ctrl_key() || we.meta_key()));
                cb.apply(&JsValue::UNDEFINED, &args)?;
                Ok(())
            })?);
        }

        let mut viewport = Self {
            canvas,
            ctx,
            camera,
            css_width: 800.0,
            css_height: 600.0,
            dpr: 1.0,
            _listeners: listeners,
        };
        viewport.resize(800.0, 600.0, 1.0);
        Ok(viewport)
    }

    pub fn canvas(&self) -> HtmlCanvasElement {
        self.canvas.clone()
    }

    pub fn resize(&mut self, css_width: f64, css_height: f64, dpr: f64) {
        let w = if css_width.is_finite() && css_width > 0.0 {
            css_width
        } else {
            1.0
        };
        let h = if css_height.is_finite() && css_height > 0.0 {
            css_height
        } else {
            1.0
        };
        let ratio = if dpr.is_finite() && dpr > 0.0 {
            dpr.clamp(0.5, 4.0)
        } else {
            1.0
        };
        self.css_width = w;
        self.css_height = h;
        self.dpr = ratio;
        let pw = (w * ratio).round().max(1.0) as u32;
        let ph = (h * ratio).round().max(1.0) as u32;
        if self.canvas.width() != pw {
            self.canvas.set_width(pw);
        }
        if self.canvas.height() != ph {
            self.canvas.set_height(ph);
        }
    }

    pub fn width(&self) -> f64 {
        self.css_width
    }

    pub fn height(&self) -> f64 {
        self.css_height
    }

    pub fn dpr(&self) -> f64 {
        self.dpr
    }

    pub fn tx(&self) -> f64 {
        self.camera.get().tx
    }

    pub fn ty(&self) -> f64 {
        self.camera.get().ty
    }

    pub fn scale(&self) -> f64 {
        self.camera.get().scale
    }

    pub fn set_transform(&mut self, tx: f64, ty: f64, scale: f64) {
        if tx.is_finite() && ty.is_finite() {
            self.camera.set(Camera {
                tx,
                ty,
                scale: Camera::clamp_scale(scale),
            });
        }
    }

    pub fn pan_by(&mut self, dx: f64, dy: f64) {
        let mut cam = self.camera.get();
        cam.pan_by(dx, dy);
        self.camera.set(cam);
    }

    pub fn zoom_at(&mut self, screen_x: f64, screen_y: f64, factor: f64) {
        let mut cam = self.camera.get();
        cam.zoom_at(screen_x, screen_y, factor);
        self.camera.set(cam);
    }

    pub fn reset_view(&mut self) {
        self.camera.set(Camera::default());
    }

    pub fn screen_to_world(&self, sx: f64, sy: f64) -> Vec<f64> {
        let (wx, wy) = self.camera.get().screen_to_world(sx, sy);
        vec![wx, wy]
    }

    pub fn world_to_screen(&self, wx: f64, wy: f64) -> Vec<f64> {
        let (sx, sy) = self.camera.get().world_to_screen(wx, wy);
        vec![sx, sy]
    }

    /// Begin a world-space frame: clear/fill background at HiDPI scale, then push camera transform.
    pub fn begin_frame(&self, background: &str) -> Result<(), JsValue> {
        let ctx = &self.ctx;
        ctx.set_transform(self.dpr, 0.0, 0.0, self.dpr, 0.0, 0.0)?;
        if background.is_empty() {
            ctx.clear_rect(0.0, 0.0, self.css_width, self.css_height);
        } else {
            ctx.set_fill_style_str(background);
            ctx.fill_rect(0.0, 0.0, self.css_width, self.css_height);
        }
        ctx.save();
        let cam = self.camera.get();
        ctx.translate(cam.tx, cam.ty)?;
        ctx.scale(cam.scale, cam.scale)?;
        Ok(())
    }

    /// End the world-space frame.
    pub fn end_frame(&self) {
        self.ctx.restore();
    }

    /// Paint a single bond using `snapchem-bond-geometry` directly in world coordinates.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_bond(
        &self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        shape: u32,
        orientation: u32,
        labels: u32,
        ends: u32,
        color: &str,
        width: f64,
        spacing: f64,
        shortening: f64,
        wedge: f64,
        period: f64,
        alpha: f64,
    ) -> Result<(), JsValue> {
        let dx = x2 - x1;
        let dy = y2 - y1;
        let length = dx.hypot(dy);
        if !length.is_finite() || length < 1e-4 {
            return Ok(());
        }
        let kind = BondKind::from(shape);
        let mut coords = vec![0.0; kind.coordinate_count(length)];
        kind.write(
            &mut coords,
            orientation,
            labels,
            ends,
            length,
            BondStyle {
                spacing,
                shortening,
                wedge,
                period,
            },
        );
        let stride = if matches!(kind, BondKind::Wedge | BondKind::Wavy) {
            coords.len()
        } else {
            4
        };
        let count = coords.len() / stride;
        let ctx = &self.ctx;
        ctx.save();
        ctx.translate(x1, y1)?;
        ctx.rotate(dy.atan2(dx))?;
        ctx.set_global_alpha(alpha.clamp(0.0, 1.0));
        ctx.set_line_cap(if matches!(kind, BondKind::Hashed | BondKind::Wavy) {
            "round"
        } else {
            "butt"
        });
        ctx.set_line_join(if matches!(kind, BondKind::Wedge | BondKind::Wavy) {
            "round"
        } else {
            "miter"
        });
        ctx.set_line_width(width);
        ctx.set_stroke_style_str(color);
        ctx.set_fill_style_str(color);

        for i in 0..count {
            let path = &coords[i * stride..(i + 1) * stride];
            if path.len() < 4 {
                continue;
            }
            ctx.begin_path();
            ctx.move_to(path[0], path[1]);
            for xy in path[2..].as_chunks::<2>().0 {
                ctx.line_to(xy[0], xy[1]);
            }
            if kind == BondKind::Wedge {
                ctx.close_path();
                ctx.fill();
            }
            if width > 0.0 {
                ctx.stroke();
            }
        }
        ctx.restore();
        Ok(())
    }

    /// Fast bulk bond painter for large scenes: `coords` is `[x1, y1, x2, y2, ...]`,
    /// `orders` is one byte per bond (`1` = single, `2` = double, `3` = triple).
    pub fn paint_bonds_batch(
        &self,
        coords: &[f64],
        orders: &[u8],
        color: &str,
        width: f64,
        spacing: f64,
    ) -> Result<(), JsValue> {
        self.paint_bonds_batch_clipped(coords, orders, &[], color, width, spacing)
    }

    /// Fast bulk bond painter with geometric atom-label clearance clipping (transparent-background safe).
    /// `clip_boxes` is optional (empty or 4 floats per bond: `[rx1, ry1, rx2, ry2]`,
    /// where `0.0, 0.0` means an unlabeled vertex).
    pub fn paint_bonds_batch_clipped(
        &self,
        coords: &[f64],
        orders: &[u8],
        clip_boxes: &[f64],
        color: &str,
        width: f64,
        spacing: f64,
    ) -> Result<(), JsValue> {
        let count = orders.len().min(coords.len() / 4);
        if count == 0 {
            return Ok(());
        }
        let has_clips = clip_boxes.len() >= count * 4;
        let ctx = &self.ctx;
        ctx.save();
        ctx.set_stroke_style_str(color);
        ctx.set_line_width(width);
        ctx.set_line_cap("round");
        ctx.set_line_join("round");
        ctx.begin_path();
        for i in 0..count {
            let mut x1 = coords[i * 4];
            let mut y1 = coords[i * 4 + 1];
            let mut x2 = coords[i * 4 + 2];
            let mut y2 = coords[i * 4 + 3];
            if has_clips {
                let Some((cx1, cy1, cx2, cy2)) = clip_segment_by_boxes(
                    x1,
                    y1,
                    x2,
                    y2,
                    clip_boxes[i * 4],
                    clip_boxes[i * 4 + 1],
                    clip_boxes[i * 4 + 2],
                    clip_boxes[i * 4 + 3],
                ) else {
                    continue;
                };
                x1 = cx1;
                y1 = cy1;
                x2 = cx2;
                y2 = cy2;
            }
            let order = orders[i];
            let dx = x2 - x1;
            let dy = y2 - y1;
            let len = dx.hypot(dy);
            if len < 1e-4 {
                continue;
            }
            let nx = -dy / len;
            let ny = dx / len;
            match order {
                2 => {
                    let half = spacing * 0.5;
                    ctx.move_to(x1 + nx * half, y1 + ny * half);
                    ctx.line_to(x2 + nx * half, y2 + ny * half);
                    ctx.move_to(x1 - nx * half, y1 - ny * half);
                    ctx.line_to(x2 - nx * half, y2 - ny * half);
                }
                3 => {
                    ctx.move_to(x1, y1);
                    ctx.line_to(x2, y2);
                    ctx.move_to(x1 + nx * spacing, y1 + ny * spacing);
                    ctx.line_to(x2 + nx * spacing, y2 + ny * spacing);
                    ctx.move_to(x1 - nx * spacing, y1 - ny * spacing);
                    ctx.line_to(x2 - nx * spacing, y2 - ny * spacing);
                }
                _ => {
                    ctx.move_to(x1, y1);
                    ctx.line_to(x2, y2);
                }
            }
        }
        ctx.stroke();
        ctx.restore();
        Ok(())
    }

    /// Clip a single bond's endpoints against endpoint label clearance boxes `[rx1, ry1]` and `[rx2, ry2]`.
    /// Returns `[x1, y1, x2, y2]` or an empty array if fully occluded by the label boxes.
    #[allow(clippy::too_many_arguments)]
    pub fn clip_bond_endpoints(
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        rx1: f64,
        ry1: f64,
        rx2: f64,
        ry2: f64,
    ) -> Vec<f64> {
        match clip_segment_by_boxes(x1, y1, x2, y2, rx1, ry1, rx2, ry2) {
            Some((cx1, cy1, cx2, cy2)) => vec![cx1, cy1, cx2, cy2],
            None => Vec::new(),
        }
    }

    /// Fast single-call styled bond painter using `snapchem-bond-geometry` (`BondKind`) with
    /// geometric atom-label clearance clipping. Matches original SnapChem `Edge.ts` pixel-for-pixel:
    /// ring-interior double-bond offset & shortening, wedges, hashed bonds, triple bonds, and wavy bonds.
    /// - `coords`: `[x1, y1, x2, y2, ...]` (4 floats per bond)
    /// - `shapes`: `BondKind` u32 code per bond (0=Single, 1=Double, 2=Triple, 3=Wedge, 4=Hashed, 5=Wavy, 6=DoubleEither)
    /// - `orientations`: `0`=left, `1`=right, `2`=center
    /// - `labels`: bitmask (`bit0`=v1 has label, `bit1`=v2 has label)
    /// - `ends`: bitmask (`bit0`=v1 degree==1, `bit1`=v2 degree==1)
    /// - `clip_boxes`: optional 8 floats per bond `[min_x1, min_y1, max_x1, max_y1, min_x2, min_y2, max_x2, max_y2]`
    ///   relative to each atom's `(x, y)` (all `0.0` for unlabeled vertices).
    #[allow(clippy::too_many_arguments)]
    pub fn paint_bonds_styled_batch(
        &self,
        coords: &[f64],
        shapes: &[u32],
        orientations: &[u32],
        labels: &[u32],
        ends: &[u32],
        clip_boxes: &[f64],
        color: &str,
        width: f64,
        spacing: f64,
        shortening: f64,
        wedge: f64,
        period: f64,
        alpha: f64,
    ) -> Result<(), JsValue> {
        let count = shapes.len().min(coords.len() / 4);
        if count == 0 {
            return Ok(());
        }
        let has_asym = clip_boxes.len() >= count * 8;
        let has_sym = !has_asym && clip_boxes.len() >= count * 4;
        let ctx = &self.ctx;
        let mut scratch: Vec<f64> = Vec::with_capacity(64);
        let style = BondStyle {
            spacing,
            shortening,
            wedge,
            period,
        };
        ctx.save();
        ctx.set_global_alpha(alpha.clamp(0.0, 1.0));
        ctx.set_line_width(width);
        ctx.set_stroke_style_str(color);
        ctx.set_fill_style_str(color);

        for i in 0..count {
            let x1 = coords[i * 4];
            let y1 = coords[i * 4 + 1];
            let x2 = coords[i * 4 + 2];
            let y2 = coords[i * 4 + 3];
            let kind = BondKind::from(shapes[i]);
            let orient = orientations.get(i).copied().unwrap_or(0);
            let mut lbl = labels.get(i).copied().unwrap_or(0);
            let end_mask = ends.get(i).copied().unwrap_or(0);

            if has_asym {
                let o = i * 8;
                let r1 = [
                    clip_boxes[o],
                    clip_boxes[o + 1],
                    clip_boxes[o + 2],
                    clip_boxes[o + 3],
                ];
                let r2 = [
                    clip_boxes[o + 4],
                    clip_boxes[o + 5],
                    clip_boxes[o + 6],
                    clip_boxes[o + 7],
                ];
                if matches!(
                    kind,
                    BondKind::Single | BondKind::Double | BondKind::Triple | BondKind::Crossed
                ) {
                    let strokes = compute_styled_bond_strokes(&BondGeometrySpec {
                        x1,
                        y1,
                        x2,
                        y2,
                        shape: shapes[i],
                        orient,
                        ends: end_mask,
                        spacing,
                        shortening,
                        r1,
                        r2,
                    });
                    paint_world_strokes(ctx, &strokes, width);
                    continue;
                }
                let Some((cx1, cy1, cx2, cy2)) =
                    compute_wedge_or_hash_endpoints(x1, y1, x2, y2, wedge, r1, r2)
                else {
                    continue;
                };
                if shared_rect_ray_clearance(1.0, 0.0, r1) > 0.0 {
                    lbl &= !1;
                }
                if shared_rect_ray_clearance(-1.0, 0.0, r2) > 0.0 {
                    lbl &= !2;
                }
                paint_local_bond_kind(
                    ctx,
                    &mut scratch,
                    [cx1, cy1, cx2, cy2],
                    LocalBondParams {
                        kind,
                        orient,
                        lbl,
                        end_mask,
                        width,
                    },
                    &style,
                )?;
                continue;
            }

            let (cx1, cy1, cx2, cy2) = if has_sym {
                let Some(clipped) = clip_segment_by_boxes(
                    x1,
                    y1,
                    x2,
                    y2,
                    clip_boxes[i * 4],
                    clip_boxes[i * 4 + 1],
                    clip_boxes[i * 4 + 2],
                    clip_boxes[i * 4 + 3],
                ) else {
                    continue;
                };
                clipped
            } else {
                (x1, y1, x2, y2)
            };
            paint_local_bond_kind(
                ctx,
                &mut scratch,
                [cx1, cy1, cx2, cy2],
                LocalBondParams {
                    kind,
                    orient,
                    lbl,
                    end_mask,
                    width,
                },
                &style,
            )?;
        }
        ctx.restore();
        Ok(())
    }

    /// Paint an existing bond undergoing a bond-cycle hover preview: strokes that persist
    /// into `(next_shape, next_orient)` render at full `alpha`, while strokes that will
    /// disappear or move render muted at `muted_alpha`.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_bond_cycle_existing(
        &self,
        coords: &[f64],
        cur_shape: u32,
        cur_orient: u32,
        next_shape: u32,
        next_orient: u32,
        labels: u32,
        ends: u32,
        clip_boxes: &[f64],
        color: &str,
        width: f64,
        spacing: f64,
        shortening: f64,
        wedge: f64,
        period: f64,
        alpha: f64,
        muted_alpha: f64,
    ) -> Result<(), JsValue> {
        if coords.len() < 4 {
            return Ok(());
        }
        let kind = BondKind::from(cur_shape);
        if matches!(
            kind,
            BondKind::Single | BondKind::Double | BondKind::Triple | BondKind::Crossed
        ) {
            let (r1, r2) = if clip_boxes.len() >= 8 {
                (
                    [clip_boxes[0], clip_boxes[1], clip_boxes[2], clip_boxes[3]],
                    [clip_boxes[4], clip_boxes[5], clip_boxes[6], clip_boxes[7]],
                )
            } else {
                ([0.0; 4], [0.0; 4])
            };
            let spec = BondGeometrySpec {
                x1: coords[0],
                y1: coords[1],
                x2: coords[2],
                y2: coords[3],
                shape: cur_shape,
                orient: cur_orient,
                ends,
                spacing,
                shortening,
                r1,
                r2,
            };
            let part = partition_bond_cycle_strokes(&spec, next_shape, next_orient);
            let ctx = &self.ctx;
            if !part.disappearing.is_empty() {
                ctx.save();
                ctx.set_global_alpha(muted_alpha.clamp(0.0, 1.0));
                ctx.set_line_width(width);
                ctx.set_stroke_style_str(color);
                paint_world_strokes(ctx, &part.disappearing, width);
                ctx.restore();
            }
            if !part.surviving.is_empty() {
                ctx.save();
                ctx.set_global_alpha(alpha.clamp(0.0, 1.0));
                ctx.set_line_width(width);
                ctx.set_stroke_style_str(color);
                paint_world_strokes(ctx, &part.surviving, width);
                ctx.restore();
            }
            return Ok(());
        }
        let eff_alpha = if cur_shape != next_shape || cur_orient != next_orient {
            muted_alpha
        } else {
            alpha
        };
        self.paint_bonds_styled_batch(
            &coords[..4],
            &[cur_shape],
            &[cur_orient],
            &[labels],
            &[ends],
            clip_boxes,
            color,
            width,
            spacing,
            shortening,
            wedge,
            period,
            eff_alpha,
        )
    }

    /// Paint SnapChem opaque underglow for a batch of bond segments (`strokeWidth = 10`, round cap, `opacity = 1.0`).
    pub fn paint_underglow_bonds(&self, coords: &[f64], color: &str, width: f64) {
        if coords.len() < 4 {
            return;
        }
        let ctx = &self.ctx;
        ctx.save();
        ctx.set_global_alpha(1.0);
        ctx.set_stroke_style_str(color);
        ctx.set_line_width(width);
        ctx.set_line_cap("round");
        ctx.set_line_join("round");
        ctx.begin_path();
        for seg in coords.as_chunks::<4>().0 {
            ctx.move_to(seg[0], seg[1]);
            ctx.line_to(seg[2], seg[3]);
        }
        ctx.stroke();
        ctx.restore();
    }

    /// Paint SnapChem opaque borderless rounded-rectangle underglow (for heteroatoms, text, and arrows).
    pub fn paint_underglow_rect(
        &self,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        radius: f64,
        color: &str,
    ) {
        let ctx = &self.ctx;
        let r = radius.min(width * 0.5).min(height * 0.5).max(0.0);
        ctx.save();
        ctx.set_global_alpha(1.0);
        ctx.set_fill_style_str(color);
        ctx.begin_path();
        ctx.move_to(x + r, y);
        ctx.line_to(x + width - r, y);
        ctx.quadratic_curve_to(x + width, y, x + width, y + r);
        ctx.line_to(x + width, y + height - r);
        ctx.quadratic_curve_to(x + width, y + height, x + width - r, y + height);
        ctx.line_to(x + r, y + height);
        ctx.quadratic_curve_to(x, y + height, x, y + height - r);
        ctx.line_to(x, y + r);
        ctx.quadratic_curve_to(x, y, x + r, y);
        ctx.close_path();
        ctx.fill();
        ctx.restore();
    }

    /// Paint a formal charge badge matching `Vertex.ts` (circled `+`/`−` for `|charge| == 1`, bold `2+`/`2−` otherwise).
    pub fn paint_formal_charge(
        &self,
        x: f64,
        y: f64,
        charge: i32,
        font_size: f64,
        font_family: &str,
        color: &str,
    ) -> Result<(), JsValue> {
        self.paint_formal_charge_weighted(x, y, charge, font_size, font_family, 700, color)
    }

    /// Paint a formal charge badge with an explicit CSS font weight (`400..=700`).
    #[allow(clippy::too_many_arguments)]
    pub fn paint_formal_charge_weighted(
        &self,
        x: f64,
        y: f64,
        charge: i32,
        font_size: f64,
        font_family: &str,
        font_weight: u16,
        color: &str,
    ) -> Result<(), JsValue> {
        if charge == 0 {
            return Ok(());
        }
        let weight = normalize_font_weight(font_weight);
        let ctx = &self.ctx;
        let sign = if charge > 0 { "+" } else { "−" };
        let abs_c = charge.unsigned_abs();
        let label = if abs_c == 1 {
            sign.to_owned()
        } else {
            format!("{abs_c}{sign}")
        };
        ctx.save();
        if abs_c == 1 {
            ctx.begin_path();
            ctx.arc(x, y, font_size * 0.45, 0.0, std::f64::consts::TAU)?;
            ctx.set_stroke_style_str(color);
            ctx.set_line_width(1.2);
            ctx.stroke();
        }
        ctx.set_fill_style_str(color);
        let badge_font = format!("{weight} {}px {}", font_size * 0.85, font_family);
        ctx.set_font(&badge_font);
        ctx.set_text_align("center");
        ctx.set_text_baseline("middle");
        let dy = ctx
            .measure_text(&label)
            .ok()
            .map(|tm| {
                let asc = tm.actual_bounding_box_ascent();
                let desc = tm.actual_bounding_box_descent();
                if asc.is_finite() && desc.is_finite() && asc > 0.0 && desc >= 0.0 {
                    ((asc - desc) * 0.5).clamp(-font_size * 0.2, font_size * 0.2)
                } else {
                    0.0
                }
            })
            .unwrap_or(0.0);
        ctx.fill_text(&label, x, y + dy)?;
        ctx.restore();
        Ok(())
    }

    /// Paint an independent formal-charge glyph (`+`, `−`, `2+`, `2−`) optically centered at `(x, y)`.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_charge_glyph(
        &self,
        x: f64,
        y: f64,
        text: &str,
        font_size: f64,
        font_family: &str,
        color: &str,
        alpha: f64,
    ) -> Result<(), JsValue> {
        self.paint_charge_glyph_weighted(x, y, text, font_size, font_family, 700, color, alpha)
    }

    /// Paint an independent formal-charge glyph with an explicit CSS font weight (`400..=700`).
    #[allow(clippy::too_many_arguments)]
    pub fn paint_charge_glyph_weighted(
        &self,
        x: f64,
        y: f64,
        text: &str,
        font_size: f64,
        font_family: &str,
        font_weight: u16,
        color: &str,
        alpha: f64,
    ) -> Result<(), JsValue> {
        if text.is_empty() {
            return Ok(());
        }
        let weight = normalize_font_weight(font_weight);
        let ctx = &self.ctx;
        ctx.save();
        ctx.set_global_alpha(alpha.clamp(0.0, 1.0));
        ctx.set_fill_style_str(color);
        ctx.set_font(&format!("{weight} {}px {}", font_size, font_family));
        ctx.set_text_align("center");
        ctx.set_text_baseline("middle");
        let dy = ctx
            .measure_text(text)
            .ok()
            .map(|tm| {
                let asc = tm.actual_bounding_box_ascent();
                let desc = tm.actual_bounding_box_descent();
                if asc.is_finite() && desc.is_finite() && asc > 0.0 && desc >= 0.0 {
                    ((asc - desc) * 0.5).clamp(-font_size * 0.2, font_size * 0.2)
                } else {
                    0.0
                }
            })
            .unwrap_or(0.0);
        ctx.fill_text(text, x, y + dy)?;
        ctx.restore();
        Ok(())
    }

    /// Measure the exact asymmetric clearance box `[min_x, min_y, max_x, max_y]` relative to `(0, 0)`
    /// for an anchored atom label (bold `700` main font, `0.8` subscript/superscript ratio,
    /// leading/inline isotopes, formal charges, and vertical `\n`-stacked hydrogens).
    pub fn measure_atom_label_anchored(
        &self,
        element: &str,
        text: &str,
        charge: i32,
        anchor_right: bool,
        font_size: f64,
        font_family: &str,
    ) -> Result<Vec<f64>, JsValue> {
        self.measure_atom_label_anchored_weighted(
            element,
            text,
            charge,
            anchor_right,
            font_size,
            font_family,
            700,
        )
    }

    /// Measure the exact asymmetric clearance box `[min_x, min_y, max_x, max_y]` relative to `(0, 0)`
    /// for an anchored atom label with an explicit CSS font weight (`400..=700`).
    #[allow(clippy::too_many_arguments)]
    pub fn measure_atom_label_anchored_weighted(
        &self,
        element: &str,
        text: &str,
        charge: i32,
        anchor_right: bool,
        font_size: f64,
        font_family: &str,
        font_weight: u16,
    ) -> Result<Vec<f64>, JsValue> {
        if text.is_empty() {
            return Ok(vec![0.0, 0.0, 0.0, 0.0]);
        }
        let metrics = self.measure_anchored_layout_weighted(
            element,
            text,
            charge,
            anchor_right,
            font_size,
            font_family,
            font_weight,
        )?;
        Ok(metrics.clip_rect.to_vec())
    }

    /// Measure the exact asymmetric clearance box `[min_x, min_y, max_x, max_y]` relative to `(0, 0)`
    /// for an anchored atom label displaced by `(dx, dy)` from the atom vertex.
    #[allow(clippy::too_many_arguments)]
    pub fn measure_atom_label_anchored_offset(
        &self,
        element: &str,
        text: &str,
        charge: i32,
        anchor_right: bool,
        dx: f64,
        dy: f64,
        font_size: f64,
        font_family: &str,
    ) -> Result<Vec<f64>, JsValue> {
        if text.is_empty() {
            return Ok(vec![0.0, 0.0, 0.0, 0.0]);
        }
        let mut rect = self.measure_atom_label_anchored(
            element,
            text,
            charge,
            anchor_right,
            font_size,
            font_family,
        )?;
        if rect.len() == 4 && dx.is_finite() && dy.is_finite() {
            rect[0] += dx;
            rect[1] += dy;
            rect[2] += dx;
            rect[3] += dy;
        }
        Ok(rect)
    }

    /// Paint an atom label anchored at `(x, y)` on the primary element symbol (e.g., `O` in `OH`/`HO`,
    /// `N` in `NH2`/`H2N`, `NH3+`, `13CH3`, `H2\nN`), matching original SnapChem bold `700` glyphs,
    /// `0.8` subscripts/superscripts, and inline CPK superscript charge (`+`/`−`).
    #[allow(clippy::too_many_arguments)]
    pub fn paint_atom_label_anchored(
        &self,
        x: f64,
        y: f64,
        element: &str,
        text: &str,
        charge: i32,
        anchor_right: bool,
        color: &str,
        font_size: f64,
        font_family: &str,
        alpha: f64,
    ) -> Result<Vec<f64>, JsValue> {
        self.paint_atom_label_anchored_weighted(
            x,
            y,
            element,
            text,
            charge,
            anchor_right,
            color,
            font_size,
            font_family,
            700,
            alpha,
        )
    }

    /// Paint an anchored atom label with an explicit CSS font weight (`400..=700`).
    #[allow(clippy::too_many_arguments)]
    pub fn paint_atom_label_anchored_weighted(
        &self,
        x: f64,
        y: f64,
        element: &str,
        text: &str,
        charge: i32,
        anchor_right: bool,
        color: &str,
        font_size: f64,
        font_family: &str,
        font_weight: u16,
        alpha: f64,
    ) -> Result<Vec<f64>, JsValue> {
        if text.is_empty() {
            return Ok(vec![x, y, 0.0, 0.0]);
        }
        let weight = normalize_font_weight(font_weight);
        let metrics = self.measure_anchored_layout_weighted(
            element,
            text,
            charge,
            anchor_right,
            font_size,
            font_family,
            weight,
        )?;
        let main_font = format!("{weight} {}px {}", font_size, font_family);
        let sub_size = (font_size * SUBSCRIPT_FONT_RATIO).max(8.0);
        let sub_font = format!("{weight} {}px {}", sub_size, font_family);
        let sup_size = (font_size * SUPERSCRIPT_FONT_RATIO).max(7.5);
        let sup_font = format!("{weight} {}px {}", sup_size, font_family);
        let ctx = &self.ctx;
        ctx.save();
        ctx.set_global_alpha(alpha.clamp(0.0, 1.0));
        ctx.set_fill_style_str(color);
        ctx.set_text_align("left");
        ctx.set_text_baseline("middle");
        ctx.set_font(&main_font);
        let cap_center_dy = ctx
            .measure_text("H")
            .ok()
            .map(|tm| {
                let asc = tm.actual_bounding_box_ascent();
                let desc = tm.actual_bounding_box_descent();
                if asc.is_finite() && desc.is_finite() && asc > 0.0 && desc >= 0.0 {
                    ((asc - desc) * 0.5).clamp(0.0, font_size * 0.18)
                } else {
                    0.0
                }
            })
            .unwrap_or(0.0);
        for line in &metrics.lines {
            for run in &line.runs {
                ctx.set_font(match run.kind {
                    LabelRunKind::Normal => &main_font,
                    LabelRunKind::Subscript => &sub_font,
                    LabelRunKind::Superscript => &sup_font,
                });
                let baseline_shift = if run.kind == LabelRunKind::Superscript {
                    0.0
                } else {
                    cap_center_dy
                };
                ctx.fill_text(&run.text, x + run.x, y + run.y + baseline_shift)?;
            }
        }
        ctx.restore();
        Ok(vec![
            x + metrics.rel_start_x,
            y - font_size * 0.5,
            metrics.total_w,
            font_size,
        ])
    }

    /// Measure the geometric clearance half-box `[half_w, half_h]` for an atom label
    /// so bonds can be clipped cleanly at the glyph boundary without an opaque background halo.
    pub fn measure_atom_label_box(
        &self,
        text: &str,
        font_size: f64,
        font_family: &str,
    ) -> Result<Vec<f64>, JsValue> {
        if text.is_empty() {
            return Ok(vec![0.0, 0.0]);
        }
        let ctx = &self.ctx;
        ctx.save();
        let main_font = format!("normal 400 {}px {}", font_size, font_family);
        let sub_size = (font_size * 0.8).max(8.0);
        let sub_font = format!("normal 600 {}px {}", sub_size, font_family);
        let mut total_w = 0.0;
        let mut buf = String::new();
        let mut cur_sub = false;
        for ch in text.chars() {
            let is_sub = ch.is_ascii_digit();
            if !buf.is_empty() && is_sub != cur_sub {
                ctx.set_font(if cur_sub { &sub_font } else { &main_font });
                total_w += ctx.measure_text(&buf)?.width();
                buf.clear();
            }
            cur_sub = is_sub;
            buf.push(ch);
        }
        if !buf.is_empty() {
            ctx.set_font(if cur_sub { &sub_font } else { &main_font });
            total_w += ctx.measure_text(&buf)?.width();
        }
        ctx.restore();
        // Match SnapChem Theme.ts: atom_label_horizontal_clearance_px = 2.6, vertical = 2.6
        let rx = (total_w * 0.5 + 2.6).max(font_size * 0.52);
        let ry = font_size * 0.5 + 2.6;
        Ok(vec![rx, ry])
    }

    /// Paint a heteroatom or terminal carbon label with an optional background halo
    /// so bonds do not cross through the glyph, plus automatic numeric subscripts.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_atom_label(
        &self,
        x: f64,
        y: f64,
        text: &str,
        color: &str,
        font_size: f64,
        font_family: &str,
        halo_bg: &str,
        alpha: f64,
    ) -> Result<(), JsValue> {
        if text.is_empty() {
            return Ok(());
        }
        let ctx = &self.ctx;
        ctx.save();
        ctx.set_global_alpha(alpha.clamp(0.0, 1.0));
        let main_font = format!("600 {}px {}", font_size, font_family);
        let sub_size = (font_size * 0.72).max(8.0);
        let sub_font = format!("600 {}px {}", sub_size, font_family);

        // Measure total width across normal and subscript runs.
        let mut total_w = 0.0;
        let mut runs: Vec<(String, bool, f64)> = Vec::new();
        let mut buf = String::new();
        let mut cur_sub = false;
        for ch in text.chars() {
            let is_sub = ch.is_ascii_digit();
            if !buf.is_empty() && is_sub != cur_sub {
                ctx.set_font(if cur_sub { &sub_font } else { &main_font });
                let w = ctx.measure_text(&buf)?.width();
                total_w += w;
                runs.push((std::mem::take(&mut buf), cur_sub, w));
            }
            cur_sub = is_sub;
            buf.push(ch);
        }
        if !buf.is_empty() {
            ctx.set_font(if cur_sub { &sub_font } else { &main_font });
            let w = ctx.measure_text(&buf)?.width();
            total_w += w;
            runs.push((buf, cur_sub, w));
        }

        if !halo_bg.is_empty() {
            ctx.set_fill_style_str(halo_bg);
            let rx = (total_w * 0.5 + 3.0).max(font_size * 0.55);
            let ry = font_size * 0.62;
            ctx.begin_path();
            let _ = ctx.ellipse(x, y, rx, ry, 0.0, 0.0, std::f64::consts::TAU);
            ctx.fill();
        }

        ctx.set_fill_style_str(color);
        ctx.set_text_align("left");
        ctx.set_text_baseline("middle");
        let mut cursor_x = x - total_w * 0.5;
        for (segment, is_sub, seg_w) in runs {
            ctx.set_font(if is_sub { &sub_font } else { &main_font });
            let dy = if is_sub { font_size * 0.24 } else { 0.0 };
            ctx.fill_text(&segment, cursor_x, y + dy)?;
            cursor_x += seg_w;
        }
        ctx.restore();
        Ok(())
    }

    pub fn paint_atom_highlight(
        &self,
        x: f64,
        y: f64,
        radius: f64,
        fill: &str,
        stroke: &str,
        line_width: f64,
    ) -> Result<(), JsValue> {
        let ctx = &self.ctx;
        ctx.save();
        ctx.begin_path();
        ctx.arc(x, y, radius.max(1.0), 0.0, std::f64::consts::TAU)?;
        if !fill.is_empty() {
            ctx.set_fill_style_str(fill);
            ctx.fill();
        }
        if !stroke.is_empty() && line_width > 0.0 {
            ctx.set_stroke_style_str(stroke);
            ctx.set_line_width(line_width);
            ctx.stroke();
        }
        ctx.restore();
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint_bond_highlight(
        &self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        color: &str,
        width: f64,
        alpha: f64,
    ) {
        let ctx = &self.ctx;
        ctx.save();
        ctx.set_global_alpha(alpha.clamp(0.0, 1.0));
        ctx.set_stroke_style_str(color);
        ctx.set_line_width(width);
        ctx.set_line_cap("round");
        ctx.begin_path();
        ctx.move_to(x1, y1);
        ctx.line_to(x2, y2);
        ctx.stroke();
        ctx.restore();
    }

    pub fn paint_marquee(
        &self,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        fill: &str,
        stroke: &str,
    ) -> Result<(), JsValue> {
        let ctx = &self.ctx;
        ctx.save();
        if !fill.is_empty() {
            if !fill.starts_with("rgba(") {
                ctx.set_global_alpha(0.15);
            }
            ctx.set_fill_style_str(fill);
            ctx.fill_rect(x, y, width, height);
            ctx.set_global_alpha(1.0);
        }
        if !stroke.is_empty() {
            let dash = Array::of2(&JsValue::from_f64(4.0), &JsValue::from_f64(4.0));
            ctx.set_line_dash(&dash)?;
            ctx.set_stroke_style_str(stroke);
            ctx.set_line_width(2.0 / self.camera.get().scale.max(0.25));
            ctx.stroke_rect(x, y, width, height);
        }
        ctx.restore();
        Ok(())
    }

    pub fn paint_lasso(&self, points: &[f64], fill: &str, stroke: &str) -> Result<(), JsValue> {
        if points.len() < 4 {
            return Ok(());
        }
        let ctx = &self.ctx;
        ctx.save();
        ctx.begin_path();
        ctx.move_to(points[0], points[1]);
        for xy in points[2..].as_chunks::<2>().0 {
            ctx.line_to(xy[0], xy[1]);
        }
        ctx.close_path();
        if !fill.is_empty() {
            if !fill.starts_with("rgba(") {
                ctx.set_global_alpha(0.15);
            }
            ctx.set_fill_style_str(fill);
            ctx.fill();
            ctx.set_global_alpha(1.0);
        }
        if !stroke.is_empty() {
            let dash = Array::of2(&JsValue::from_f64(4.0), &JsValue::from_f64(4.0));
            ctx.set_line_dash(&dash)?;
            ctx.set_stroke_style_str(stroke);
            ctx.set_line_width(2.0 / self.camera.get().scale.max(0.25));
            ctx.stroke();
        }
        ctx.restore();
        Ok(())
    }

    /// Paint hover ghost segments (`[x1, y1, x2, y2, ...]`) in one batched path.
    pub fn paint_ghost_segments(
        &self,
        segments: &[f64],
        color: &str,
        width: f64,
        dashed: bool,
        alpha: f64,
    ) -> Result<(), JsValue> {
        if segments.len() < 4 {
            return Ok(());
        }
        let ctx = &self.ctx;
        ctx.save();
        ctx.set_global_alpha(alpha.clamp(0.0, 1.0));
        ctx.set_stroke_style_str(color);
        ctx.set_line_width(width);
        ctx.set_line_cap("round");
        if dashed {
            let dash = Array::of2(&JsValue::from_f64(4.0), &JsValue::from_f64(3.0));
            ctx.set_line_dash(&dash)?;
        }
        ctx.begin_path();
        for seg in segments.as_chunks::<4>().0 {
            ctx.move_to(seg[0], seg[1]);
            ctx.line_to(seg[2], seg[3]);
        }
        ctx.stroke();
        ctx.restore();
        Ok(())
    }

    /// Paint a reaction arrow directly in world space using one color for shaft and head.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_arrow(
        &self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        stroke: &str,
        width: f64,
        head_len: f64,
        head_width: f64,
    ) -> Result<(), JsValue> {
        self.paint_arrow_styled(x1, y1, x2, y2, stroke, stroke, width, head_len, head_width)
    }

    /// Paint a reaction arrow directly in world space with separate shaft `stroke` and arrowhead `fill`.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_arrow_styled(
        &self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        stroke: &str,
        fill: &str,
        width: f64,
        head_len: f64,
        head_width: f64,
    ) -> Result<(), JsValue> {
        self.paint_arrow_styled_alpha(
            x1, y1, x2, y2, stroke, fill, width, head_len, head_width, 1.0,
        )
    }

    /// Paint a reaction arrow in world space with separate shaft `stroke`, arrowhead `fill`, and `alpha`.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_arrow_styled_alpha(
        &self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        stroke: &str,
        fill: &str,
        width: f64,
        head_len: f64,
        head_width: f64,
        alpha: f64,
    ) -> Result<(), JsValue> {
        let dx = x2 - x1;
        let dy = y2 - y1;
        let len = dx.hypot(dy);
        if len < 1e-4 {
            return Ok(());
        }
        let effective_fill = if fill.trim().is_empty() { stroke } else { fill };
        let eff_head_len = head_len.max(width * 2.8).min(len);
        let eff_head_w = head_width.max(width * 2.4);
        let ux = dx / len;
        let uy = dy / len;
        let shaft_trim = (eff_head_len * 0.85).min(len);
        let angle = dy.atan2(dx);
        let ctx = &self.ctx;
        ctx.save();
        ctx.set_global_alpha(alpha.clamp(0.0, 1.0));
        ctx.set_stroke_style_str(stroke);
        ctx.set_fill_style_str(effective_fill);
        ctx.set_line_width(width);
        ctx.set_line_cap("butt");
        if len > shaft_trim + 0.5 {
            ctx.begin_path();
            ctx.move_to(x1, y1);
            ctx.line_to(x2 - ux * shaft_trim, y2 - uy * shaft_trim);
            ctx.stroke();
        }

        ctx.translate(x2, y2)?;
        ctx.rotate(angle)?;
        ctx.begin_path();
        ctx.move_to(0.0, 0.0);
        ctx.line_to(-eff_head_len, -eff_head_w * 0.5);
        ctx.line_to(-eff_head_len, eff_head_w * 0.5);
        ctx.close_path();
        ctx.fill();
        ctx.restore();
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint_text_styled_alpha(
        &self,
        x: f64,
        y: f64,
        content: &str,
        font_size: f64,
        font_family: &str,
        fill: &str,
        bold: bool,
        italic: bool,
        underline: bool,
        alpha: f64,
    ) -> Result<(), JsValue> {
        let style_str = if italic { "italic" } else { "normal" };
        let weight_str = if bold { "700" } else { "normal" };
        let ctx = &self.ctx;
        ctx.save();
        ctx.set_global_alpha(alpha.clamp(0.0, 1.0));
        ctx.set_font(&format!(
            "{style_str} {weight_str} {font_size}px {font_family}"
        ));
        ctx.set_text_baseline("top");
        ctx.set_text_align("left");
        ctx.set_fill_style_str(fill);
        if underline {
            ctx.set_stroke_style_str(fill);
            ctx.set_line_width((font_size * 0.075).max(1.0));
            ctx.set_line_cap("butt");
        }
        for (i, line) in content.split('\n').enumerate() {
            let line_y = y + i as f64 * font_size * 1.2;
            ctx.fill_text(line, x, line_y)?;
            if underline && !line.is_empty() {
                if let Ok(m) = ctx.measure_text(line) {
                    let w = m.width();
                    if w.is_finite() && w > 0.0 {
                        let ul_y = line_y + font_size * 0.98;
                        ctx.begin_path();
                        ctx.move_to(x, ul_y);
                        ctx.line_to(x + w, ul_y);
                        ctx.stroke();
                    }
                }
            }
        }
        ctx.restore();
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint_text_styled(
        &self,
        x: f64,
        y: f64,
        content: &str,
        font_size: f64,
        font_family: &str,
        fill: &str,
        bold: bool,
        italic: bool,
        underline: bool,
    ) -> Result<(), JsValue> {
        self.paint_text_styled_alpha(
            x,
            y,
            content,
            font_size,
            font_family,
            fill,
            bold,
            italic,
            underline,
            1.0,
        )
    }

    pub fn paint_text(
        &self,
        x: f64,
        y: f64,
        content: &str,
        font_size: f64,
        font_family: &str,
        fill: &str,
    ) -> Result<(), JsValue> {
        self.paint_text_styled(
            x,
            y,
            content,
            font_size,
            font_family,
            fill,
            false,
            false,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint_text_alpha(
        &self,
        x: f64,
        y: f64,
        content: &str,
        font_size: f64,
        font_family: &str,
        fill: &str,
        alpha: f64,
    ) -> Result<(), JsValue> {
        self.paint_text_styled_alpha(
            x,
            y,
            content,
            font_size,
            font_family,
            fill,
            false,
            false,
            false,
            alpha,
        )
    }

    /// Paint a bold, thicker-stroke stereochemistry descriptor (`(R)`, `(S)`, `(E)`, `(Z)`)
    /// centered at `(x, y)` with a subtle background halo for crisp contrast over nearby ink.
    pub fn paint_stereo_label(
        &self,
        x: f64,
        y: f64,
        text: &str,
        font_family: &str,
        color: &str,
        halo_color: &str,
    ) -> Result<(), JsValue> {
        let ctx = &self.ctx;
        ctx.save();
        ctx.set_font(&format!("italic 700 11.5px {font_family}"));
        ctx.set_text_baseline("middle");
        ctx.set_text_align("center");
        ctx.set_line_join("round");
        if !halo_color.is_empty() {
            ctx.set_stroke_style_str(halo_color);
            ctx.set_line_width(3.2);
            ctx.stroke_text(text, x, y)?;
        }
        ctx.set_fill_style_str(color);
        ctx.fill_text(text, x, y)?;
        ctx.set_stroke_style_str(color);
        ctx.set_line_width(0.55);
        ctx.stroke_text(text, x, y)?;
        ctx.restore();
        Ok(())
    }

    /// Paint a decorative visual rectangle (`VisualRectNode`) directly in world space.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_visual_rect(
        &self,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        stroke: &str,
        fill: &str,
        stroke_width: f64,
        dashed: bool,
        label: &str,
        font_family: &str,
    ) -> Result<(), JsValue> {
        if !x.is_finite()
            || !y.is_finite()
            || !width.is_finite()
            || !height.is_finite()
            || width.abs() < 1e-4
            || height.abs() < 1e-4
        {
            return Ok(());
        }
        let (rx, rw) = if width >= 0.0 {
            (x, width)
        } else {
            (x + width, -width)
        };
        let (ry, rh) = if height >= 0.0 {
            (y, height)
        } else {
            (y + height, -height)
        };
        let effective_stroke = if stroke.trim().is_empty() {
            "#10b981"
        } else {
            stroke
        };
        let lw = if stroke_width.is_finite() && stroke_width > 0.0 {
            stroke_width
        } else {
            1.5
        };

        let ctx = &self.ctx;
        ctx.save();
        if !fill.trim().is_empty() {
            ctx.save();
            let trimmed_fill = fill.trim_start();
            if !trimmed_fill.starts_with("rgba(") && !trimmed_fill.starts_with("hsla(") {
                ctx.set_global_alpha(0.14);
            }
            ctx.set_fill_style_str(fill);
            ctx.fill_rect(rx, ry, rw, rh);
            ctx.restore();
        }
        ctx.set_stroke_style_str(effective_stroke);
        ctx.set_line_width(lw);
        if dashed {
            let dash = Array::of2(&JsValue::from_f64(6.0), &JsValue::from_f64(4.0));
            ctx.set_line_dash(&dash)?;
        } else {
            let empty = Array::new();
            ctx.set_line_dash(&empty)?;
        }
        ctx.stroke_rect(rx, ry, rw, rh);
        if dashed {
            let empty = Array::new();
            ctx.set_line_dash(&empty)?;
        }
        let trimmed_label = label.trim();
        if !trimmed_label.is_empty() {
            let fam = if font_family.trim().is_empty() {
                "Inter, system-ui, -apple-system, sans-serif"
            } else {
                font_family
            };
            ctx.set_font(&format!("600 11.5px {fam}"));
            ctx.set_text_baseline("top");
            ctx.set_text_align("left");
            ctx.set_fill_style_str(effective_stroke);
            ctx.fill_text(trimmed_label, rx + 6.0, ry + 4.0)?;
        }
        ctx.restore();
        Ok(())
    }

    pub fn paint_pivot(&self, x: f64, y: f64, color: &str) -> Result<(), JsValue> {
        let ctx = &self.ctx;
        ctx.save();
        ctx.set_stroke_style_str(color);
        ctx.set_fill_style_str(color);
        ctx.set_line_width(1.5);
        ctx.begin_path();
        ctx.arc(x, y, 5.0, 0.0, std::f64::consts::TAU)?;
        ctx.stroke();
        ctx.begin_path();
        ctx.move_to(x - 8.0, y);
        ctx.line_to(x + 8.0, y);
        ctx.move_to(x, y - 8.0);
        ctx.line_to(x, y + 8.0);
        ctx.stroke();
        ctx.restore();
        Ok(())
    }

    pub fn paint_rect_selection_highlight(
        &self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        color: &str,
        show_handles: bool,
    ) {
        let rx = x.min(x + w);
        let ry = y.min(y + h);
        let rw = w.abs();
        let rh = h.abs();
        let ctx = &self.ctx;
        ctx.save();
        ctx.set_stroke_style_str(color);
        ctx.set_line_join("round");
        ctx.set_global_alpha(0.32);
        ctx.set_line_width(7.0);
        ctx.stroke_rect(rx, ry, rw, rh);
        ctx.set_global_alpha(0.92);
        ctx.set_line_width(1.6);
        ctx.stroke_rect(rx, ry, rw, rh);
        if show_handles {
            ctx.set_global_alpha(1.0);
            ctx.set_fill_style_str(color);
            for (hx, hy) in [(rx, ry), (rx + rw, ry), (rx + rw, ry + rh), (rx, ry + rh)] {
                ctx.fill_rect(hx - 3.0, hy - 3.0, 6.0, 6.0);
            }
        }
        ctx.restore();
    }

    pub fn paint_arrow_selection_handles(&self, x1: f64, y1: f64, x2: f64, y2: f64, color: &str) {
        let ctx = &self.ctx;
        ctx.save();
        ctx.set_global_alpha(1.0);
        ctx.set_fill_style_str(color);
        for (hx, hy) in [(x1, y1), (x2, y2)] {
            ctx.fill_rect(hx - 3.0, hy - 3.0, 6.0, 6.0);
        }
        ctx.restore();
    }

    /// Paint smooth circular join dots (`radius = bond_thickness / 2`) at world `(x, y)` pairs.
    pub fn paint_vertex_join_dots(
        &self,
        centers: &[f64],
        radius: f64,
        color: &str,
        alpha: f64,
    ) -> Result<(), JsValue> {
        if centers.len() < 2 || !radius.is_finite() || radius <= 0.0 {
            return Ok(());
        }
        let ctx = &self.ctx;
        ctx.save();
        ctx.set_global_alpha(alpha.clamp(0.0, 1.0));
        ctx.set_fill_style_str(color);
        ctx.begin_path();
        for xy in centers.as_chunks::<2>().0 {
            let (x, y) = (xy[0], xy[1]);
            if x.is_finite() && y.is_finite() {
                ctx.move_to(x + radius, y);
                ctx.arc(x, y, radius, 0.0, std::f64::consts::TAU)?;
            }
        }
        ctx.fill();
        ctx.restore();
        Ok(())
    }
}

struct LocalBondParams {
    kind: BondKind,
    orient: u32,
    lbl: u32,
    end_mask: u32,
    width: f64,
}

fn paint_world_strokes(
    ctx: &CanvasRenderingContext2d,
    strokes: &[crate::atom_label::ClippedStroke],
    width: f64,
) {
    if strokes.is_empty() || width <= 0.0 {
        return;
    }
    ctx.save();
    ctx.set_line_cap("butt");
    ctx.set_line_join("miter");
    ctx.begin_path();
    for s in strokes {
        ctx.move_to(s.x1, s.y1);
        ctx.line_to(s.x2, s.y2);
    }
    ctx.stroke();
    ctx.restore();
}

fn paint_local_bond_kind(
    ctx: &CanvasRenderingContext2d,
    scratch: &mut Vec<f64>,
    endpoints: [f64; 4],
    params: LocalBondParams,
    style: &BondStyle,
) -> Result<(), JsValue> {
    let [x1, y1, x2, y2] = endpoints;
    let dx = x2 - x1;
    let dy = y2 - y1;
    let length = dx.hypot(dy);
    if !length.is_finite() || length < 1e-4 {
        return Ok(());
    }
    let needed = params.kind.coordinate_count(length);
    if needed == 0 {
        return Ok(());
    }
    scratch.resize(needed, 0.0);
    params.kind.write(
        scratch,
        params.orient,
        params.lbl,
        params.end_mask,
        length,
        BondStyle {
            spacing: style.spacing,
            shortening: style.shortening,
            wedge: style.wedge,
            period: style.period,
        },
    );
    let stride = if matches!(params.kind, BondKind::Wedge | BondKind::Wavy) {
        needed
    } else {
        4
    };
    let strokes = needed / stride;

    ctx.save();
    ctx.translate(x1, y1)?;
    ctx.rotate(dy.atan2(dx))?;
    ctx.set_line_cap(
        if matches!(params.kind, BondKind::Hashed | BondKind::Wavy) {
            "round"
        } else {
            "butt"
        },
    );
    ctx.set_line_join(if matches!(params.kind, BondKind::Wedge | BondKind::Wavy) {
        "round"
    } else {
        "miter"
    });
    for s in 0..strokes {
        let path = &scratch[s * stride..(s + 1) * stride];
        if path.len() < 4 {
            continue;
        }
        ctx.begin_path();
        ctx.move_to(path[0], path[1]);
        for xy in path[2..].as_chunks::<2>().0 {
            ctx.line_to(xy[0], xy[1]);
        }
        if params.kind == BondKind::Wedge {
            ctx.close_path();
            ctx.fill();
        }
        if params.width > 0.0 {
            ctx.stroke();
        }
    }
    ctx.restore();
    Ok(())
}

fn normalize_font_weight(weight: u16) -> u16 {
    match weight {
        ..=449 => 400,
        450..=549 => 500,
        550..=649 => 600,
        _ => 700,
    }
}

impl CanvasViewport {
    #[allow(clippy::too_many_arguments)]
    fn measure_anchored_layout_weighted(
        &self,
        element: &str,
        text: &str,
        charge: i32,
        anchor_right: bool,
        font_size: f64,
        font_family: &str,
        font_weight: u16,
    ) -> Result<AnchoredLabelMetrics, JsValue> {
        let weight = normalize_font_weight(font_weight);
        let ctx = &self.ctx;
        ctx.save();
        let main_font = format!("{weight} {}px {}", font_size, font_family);
        let sub_size = (font_size * SUBSCRIPT_FONT_RATIO).max(8.0);
        let sub_font = format!("{weight} {}px {}", sub_size, font_family);
        let sup_size = (font_size * SUPERSCRIPT_FONT_RATIO).max(7.5);
        let sup_font = format!("{weight} {}px {}", sup_size, font_family);
        let mut measure_err: Option<JsValue> = None;
        let metrics = compute_anchored_layout_with(
            element,
            text,
            charge,
            anchor_right,
            font_size,
            [LABEL_PAD_X, LABEL_PAD_Y],
            |seg, kind| {
                if measure_err.is_some() || seg.is_empty() {
                    return 0.0;
                }
                ctx.set_font(match kind {
                    LabelRunKind::Normal => &main_font,
                    LabelRunKind::Subscript => &sub_font,
                    LabelRunKind::Superscript => &sup_font,
                });
                match ctx.measure_text(seg) {
                    Ok(tm) => tm.width(),
                    Err(e) => {
                        measure_err = Some(e);
                        0.0
                    }
                }
            },
        );
        ctx.restore();
        if let Some(err) = measure_err {
            return Err(err);
        }
        Ok(metrics)
    }
}

#[cfg(test)]
fn clip_segment_by_rect_boxes(
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    r1: [f64; 4],
    r2: [f64; 4],
) -> Option<(f64, f64, f64, f64)> {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = dx.hypot(dy);
    if !len.is_finite() || len < 1e-4 {
        return None;
    }
    let ux = dx / len;
    let uy = dy / len;
    let c1 = shared_rect_ray_clearance(ux, uy, r1);
    let c2 = shared_rect_ray_clearance(-ux, -uy, r2);
    if c1 + c2 >= len - 0.5 {
        return None;
    }
    Some((x1 + ux * c1, y1 + uy * c1, x2 - ux * c2, y2 - uy * c2))
}

fn box_ray_clearance(ux: f64, uy: f64, rx: f64, ry: f64) -> f64 {
    if !(rx > 0.0 && ry > 0.0 && rx.is_finite() && ry.is_finite()) {
        return 0.0;
    }
    let tx = if ux.abs() > 1e-9 {
        rx / ux.abs()
    } else {
        f64::INFINITY
    };
    let ty = if uy.abs() > 1e-9 {
        ry / uy.abs()
    } else {
        f64::INFINITY
    };
    tx.min(ty)
}

#[allow(clippy::too_many_arguments)]
fn clip_segment_by_boxes(
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    rx1: f64,
    ry1: f64,
    rx2: f64,
    ry2: f64,
) -> Option<(f64, f64, f64, f64)> {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = dx.hypot(dy);
    if !len.is_finite() || len < 1e-4 {
        return None;
    }
    let ux = dx / len;
    let uy = dy / len;
    let c1 = box_ray_clearance(ux, uy, rx1, ry1);
    let c2 = box_ray_clearance(ux, uy, rx2, ry2);
    if c1 + c2 >= len - 0.5 {
        return None;
    }
    Some((x1 + ux * c1, y1 + uy * c1, x2 - ux * c2, y2 - uy * c2))
}

impl Drop for CanvasViewport {
    fn drop(&mut self) {
        self.canvas.remove();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_world_roundtrip_and_pan() {
        let mut cam = Camera::default();
        cam.pan_by(40.0, -25.0);
        let (wx, wy) = cam.screen_to_world(140.0, 75.0);
        assert!((wx - 100.0).abs() < 1e-9);
        assert!((wy - 100.0).abs() < 1e-9);
        let (sx, sy) = cam.world_to_screen(wx, wy);
        assert!((sx - 140.0).abs() < 1e-9);
        assert!((sy - 75.0).abs() < 1e-9);
    }

    #[test]
    fn zoom_at_keeps_cursor_world_point_stationary() {
        let mut cam = Camera {
            tx: 30.0,
            ty: -10.0,
            scale: 1.25,
        };
        let cursor = (250.0, 180.0);
        let before = cam.screen_to_world(cursor.0, cursor.1);
        cam.zoom_at(cursor.0, cursor.1, 1.6);
        let after = cam.screen_to_world(cursor.0, cursor.1);
        assert!((before.0 - after.0).abs() < 1e-9);
        assert!((before.1 - after.1).abs() < 1e-9);
        assert!((cam.scale - 2.0).abs() < 1e-9);
    }

    #[test]
    fn zoom_clamps_to_safe_bounds() {
        let mut cam = Camera::default();
        cam.zoom_at(0.0, 0.0, 1000.0);
        assert_eq!(cam.scale, MAX_SCALE);
        cam.zoom_at(0.0, 0.0, 0.0001);
        assert_eq!(cam.scale, MIN_SCALE);
        cam.zoom_at(0.0, 0.0, f64::NAN);
        assert_eq!(cam.scale, MIN_SCALE);
    }

    #[test]
    fn clips_bonds_cleanly_at_label_clearance_boxes() {
        let (x1, y1, x2, y2) =
            clip_segment_by_boxes(0.0, 0.0, 50.0, 0.0, 0.0, 0.0, 10.0, 8.0).unwrap();
        assert!((x1 - 0.0).abs() < 1e-9 && (y1 - 0.0).abs() < 1e-9);
        assert!((x2 - 40.0).abs() < 1e-9 && (y2 - 0.0).abs() < 1e-9);

        let (vx1, vy1, vx2, vy2) =
            clip_segment_by_boxes(10.0, 0.0, 10.0, 50.0, 12.0, 9.0, 12.0, 9.0).unwrap();
        assert!((vx1 - 10.0).abs() < 1e-9 && (vy1 - 9.0).abs() < 1e-9);
        assert!((vx2 - 10.0).abs() < 1e-9 && (vy2 - 41.0).abs() < 1e-9);

        let (dx1, dy1, dx2, dy2) =
            clip_segment_by_boxes(0.0, 0.0, 40.0, 40.0, 12.0, 8.0, 0.0, 0.0).unwrap();
        assert!((dx1 - 8.0).abs() < 1e-9 && (dy1 - 8.0).abs() < 1e-9);
        assert!((dx2 - 40.0).abs() < 1e-9 && (dy2 - 40.0).abs() < 1e-9);

        assert!(clip_segment_by_boxes(0.0, 0.0, 15.0, 0.0, 10.0, 8.0, 10.0, 8.0).is_none());
    }

    #[test]
    fn anchored_label_alignment_centers_attachment_atom() {
        let fixed_measure = |seg: &str, _kind: LabelRunKind| -> f64 {
            match seg {
                "O" => 12.0,
                "Me" => 22.0,
                "OMe" => 34.0,
                "MeO" => 34.0,
                "B" => 11.0,
                "Boc" => 28.0,
                "c" => 8.0,
                "N" => 11.0,
                "H" => 11.0,
                "3" => 5.0,
                "+" => 6.0,
                _ => seg.len() as f64 * 10.0,
            }
        };

        // OMe extending right: O (width 12) centered at 0 -> start_x = -6.0
        let ome =
            compute_anchored_layout_with("O", "OMe", 0, false, 15.6, [2.6, 2.6], fixed_measure);
        assert!((ome.rel_start_x - (-6.0)).abs() < 1e-9);

        // MeO extending left: O (width 12) at right end centered at 0 -> start_x = -34 + 6 = -28.0
        let meo =
            compute_anchored_layout_with("O", "MeO", 0, true, 15.6, [2.6, 2.6], fixed_measure);
        assert!((meo.rel_start_x - (-28.0)).abs() < 1e-9);
        assert!((meo.rel_start_x + meo.total_w - 6.0).abs() < 1e-9);

        // Fallback multi-char label Boc extending left: last char 'c' (width 8) centered at 0 -> start_x = -28 + 4 = -24.0
        let boc =
            compute_anchored_layout_with("B", "Boc", 0, true, 15.6, [2.6, 2.6], fixed_measure);
        assert!((boc.rel_start_x - (-24.0)).abs() < 1e-9);
        assert!((boc.rel_start_x + boc.total_w - 4.0).abs() < 1e-9);

        // Left-extending H3N+ keeps attachment atom N centered at x=0 (body ends at +N_w/2 = +5.5).
        let h3n =
            compute_anchored_layout_with("N", "H3N", 1, true, 15.6, [1.6, 1.5], fixed_measure);
        let n_run = h3n.lines[0].runs.iter().find(|r| r.text == "N").unwrap();
        assert!((n_run.x + 5.5).abs() < 1e-9);
        assert!((h3n.body_clip_rect[2] - (5.5 + 1.6)).abs() < 1e-9);
    }

    #[test]
    fn displaced_rect_clearance_keeps_vertex_bonds_intact_and_clips_anchored() {
        let (x1, y1, x2, y2) = clip_segment_by_rect_boxes(
            0.0,
            0.0,
            50.0,
            0.0,
            [0.0, 0.0, 0.0, 0.0],
            [-30.0, -10.0, 8.0, 10.0],
        )
        .unwrap();
        assert!((x1 - 0.0).abs() < 1e-9 && (y1 - 0.0).abs() < 1e-9);
        assert!((x2 - 20.0).abs() < 1e-9 && (y2 - 0.0).abs() < 1e-9);

        let (dx1, dy1, dx2, dy2) = clip_segment_by_rect_boxes(
            0.0,
            0.0,
            0.0,
            -27.0,
            [-16.0, -24.0, 16.0, -4.0],
            [0.0, 0.0, 0.0, 0.0],
        )
        .unwrap();
        assert!((dx1 - 0.0).abs() < 1e-9 && (dy1 - 0.0).abs() < 1e-9);
        assert!((dx2 - 0.0).abs() < 1e-9 && (dy2 - (-27.0)).abs() < 1e-9);
    }
}
