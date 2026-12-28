use cursor_core::InvertTarget;
use glam::Vec2;
use tiny_skia::{BlendMode, FillRule, Paint, Path, Pixmap, Stroke, Transform};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct DotKey {
    pub center: Vec2,
    pub radius: f32,
    pub scale: f32,
    pub fill: [u8; 3],
    pub edge: [u8; 3],
    pub opacity: u8,
    pub invert: InvertTarget,
}

/// The path and its antialiased outline usually stay identical throughout a
/// fast move. Cache them separately so each still blends over the live trail
/// in the original order. No sampled desktop colors enter this cache.
#[derive(Debug)]
pub(super) struct DotStamp {
    pub key: DotKey,
    x: usize,
    y: usize,
    fill: Pixmap,
    edge: Pixmap,
    mask: Option<Pixmap>,
}

impl DotStamp {
    pub fn new(key: DotKey, path: &Path, width: u32, height: u32) -> Option<Self> {
        let bounds = path.bounds();
        let pad = key.scale + 2.0;
        let x = (bounds.left() - pad).floor() as u32;
        let y = (bounds.top() - pad).floor() as u32;
        let w = ((bounds.right() + pad).ceil() as u32)
            .min(width)
            .checked_sub(x)?;
        let h = ((bounds.bottom() + pad).ceil() as u32)
            .min(height)
            .checked_sub(y)?;
        let mut fill = Pixmap::new(w, h)?;
        let mut edge = Pixmap::new(w, h)?;
        let xf = Transform::from_translate(-(x as f32), -(y as f32));
        let mut paint = Paint::default();
        let [r, g, b] = key.fill;
        paint.set_color_rgba8(r, g, b, key.opacity);
        fill.fill_path(path, &paint, FillRule::Winding, xf, None);
        let [r, g, b] = key.edge;
        paint.set_color_rgba8(r, g, b, key.opacity);
        let stroke = Stroke {
            width: 1.25 * key.scale,
            ..Default::default()
        };
        edge.stroke_path(path, &paint, &stroke, xf, None);
        let mask = if key.invert.inverts_fill() {
            let mut layer = fill.clone();
            if !key.invert.inverts_stroke() {
                paint.blend_mode = BlendMode::Clear;
            }
            layer.stroke_path(path, &paint, &stroke, xf, None);
            Some(layer)
        } else {
            key.invert.inverts_stroke().then(|| edge.clone())
        };
        Some(Self {
            key,
            x: x as usize,
            y: y as usize,
            fill,
            edge,
            mask,
        })
    }

    pub fn draw(&self, target: &mut Pixmap, mask: Option<&mut Pixmap>) {
        // tiny-skia 0.11 uses its integer pipeline for a solid fill: at full
        // opacity it interpolates by coverage, otherwise it uses premultiplied
        // source-over. Drawing a flattened sprite here would round twice.
        let stride = target.width() as usize * 4;
        let row = self.fill.width() as usize * 4;
        let offset = |i: usize| (i + self.y) * stride + self.x * 4;
        for (layer, [r, g, b]) in [(&self.fill, self.key.fill), (&self.edge, self.key.edge)] {
            for (i, src) in layer.data().chunks_exact(row).enumerate() {
                let off = offset(i);
                let out = &mut target.data_mut()[off..off + row];
                for (dst, p) in out.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                    let a = u16::from(p[3]);
                    if a == 0 {
                        continue;
                    }
                    if self.key.opacity == 255 {
                        for (d, c) in dst.iter_mut().zip([r, g, b, 255]) {
                            *d = ((u16::from(*d) * (255 - a) + u16::from(c) * a + 255) >> 8) as u8;
                        }
                    } else {
                        for (d, &s) in dst.iter_mut().zip(p) {
                            *d = s + ((u16::from(*d) * (255 - a) + 255) >> 8) as u8;
                        }
                    }
                }
            }
        }
        if let (Some(out), Some(layer)) = (mask, &self.mask) {
            for (i, src) in layer.data().chunks_exact(row).enumerate() {
                let off = offset(i);
                out.data_mut()[off..off + row].copy_from_slice(src);
            }
        }
    }
}

#[test]
#[allow(clippy::expect_used)]
fn cached_layers_preserve_original_blend_rounding() {
    use tiny_skia::PathBuilder;

    let center = Vec2::new(24.0, 24.0);
    let path = PathBuilder::from_circle(center.x, center.y, 6.25).expect("circle");
    for opacity in [128, 255] {
        let key = DotKey {
            center,
            radius: 6.25,
            scale: 1.25,
            fill: [5, 150, 105],
            edge: [255; 3],
            opacity,
            invert: InvertTarget::Fill,
        };
        let stamp = DotStamp::new(key, &path, 48, 48).expect("stamp");
        let mut reference = Pixmap::new(48, 48).expect("target");
        for (i, p) in reference.data_mut().chunks_exact_mut(4).enumerate() {
            let a = (i * 241) as u8;
            p.copy_from_slice(&[a / 2, a / 3, a / 4, a]);
        }
        let mut cached = reference.clone();
        stamp.draw(&mut cached, None);
        let mut paint = Paint::default();
        paint.set_color_rgba8(5, 150, 105, opacity);
        reference.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        paint.set_color_rgba8(255, 255, 255, opacity);
        let stroke = Stroke {
            width: 1.25 * key.scale,
            ..Default::default()
        };
        reference.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        assert!(cached.data() == reference.data());
    }
}
