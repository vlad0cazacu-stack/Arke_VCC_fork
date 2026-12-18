//! Piese CATIA V5 (`.CATPart`): o imagine 3D a piesei, fără CATIA instalat.
//!
//! VCC fork. Cum funcționează, pe scurt:
//!
//! 1. **Citirea.** Parser-ul `catpart` (fork-ul `vlad0cazacu-stack/catpart-parser`, Apache-2.0)
//!    scoate din fișier plasa de triunghiuri pe care CATIA a salvat-o pentru afișare: lista de
//!    vârfuri (puncte x, y, z) și lista de triunghiuri (câte trei indici în lista de vârfuri).
//!    Nu e geometria exactă (B-rep), ci ce vezi pe ecran în CATIA.
//! 2. **Proiecția.** Fiecare vârf e rotit în vederea izometrică standard (Z în sus, privit dinspre
//!    +X +Y +Z), cum o arată și CATIA. După rotire, `x` și `y` sunt poziția pe ecran, iar `z`
//!    spune cât de aproape e punctul de privitor.
//! 3. **Desenarea cu z-buffer.** Pentru fiecare triunghi, pentru fiecare pixel din interiorul lui,
//!    păstrăm culoarea doar dacă punctul e mai aproape de privitor decât ce era deja desenat
//!    acolo. Așa fețele din spate nu le acoperă pe cele din față, oricare ar fi ordinea
//!    triunghiurilor.
//! 4. **Umbrirea.** Culoarea unui triunghi depinde de unghiul dintre fața lui și o lumină fixă
//!    (umbrire Lambert): fețele întoarse spre lumină sunt deschise, cele piezișe mai închise.
//! 5. **Netezirea marginilor.** Desenăm la dublul rezoluției și facem media fiecărui grup de 2×2
//!    pixeli: marginile ies fine, nu în trepte.
//!
//! Fundalul rămâne transparent, ca imaginea să arate bine și pe tema deschisă, și pe cea închisă.
//!
//! **Siguranță.** Fișierele vin de la oricine. Parser-ul e scris în Rust fără cod `unsafe`, deci
//! un fișier stricat nu poate corupe memoria. În cel mai rău caz poate provoca o „panică” (o
//! oprire controlată a funcției), pe care o prindem aici cu `catch_unwind`: piesa își păstrează
//! atunci iconița obișnuită, iar Arke merge mai departe.

use std::panic::{AssertUnwindSafe, catch_unwind};

/// Imaginea unei piese, gata de afișat: RGBA pe 8 biți, alfa direct (nepremultiplicat),
/// rândurile de sus în jos. Același format ca restul miniaturilor din Arke.
pub struct PartPicture {
    /// Lățimea în pixeli.
    pub width: u32,
    /// Înălțimea în pixeli.
    pub height: u32,
    /// Pixelii: câte 4 octeți (roșu, verde, albastru, opacitate) pe pixel.
    pub rgba: Vec<u8>,
}

/// De câte ori desenăm mai mare decât imaginea finală, pentru margini netede (vezi pasul 5).
const SUPERSAMPLE: u32 = 2;

/// Cât din latura imaginii ocupă piesa; restul e margine liberă.
const FILL: f64 = 0.88;

/// Culoarea de bază a pieselor fără culoare proprie: un gri-albastru apropiat de cel din CATIA.
const BASE_COLOR: [f64; 3] = [0.55, 0.68, 0.82];

/// Direcția luminii, în coordonatele vederii (dinspre dreapta-sus-față).
const LIGHT: [f64; 3] = [0.3, 0.5, 0.8];

/// Cât de luminoasă e o față întoarsă complet de la lumină (0 = neagră, 1 = cât cea luminată).
const AMBIENT: f64 = 0.25;

/// Imaginea 3D a unei piese CATIA, într-un pătrat cu latura `side` pixeli.
///
/// `bytes` este conținutul întreg al fișierului `.CATPart`. Întoarce `None` când fișierul nu
/// conține o plasă de triunghiuri pe care parser-ul s-o poată citi (de exemplu o piesă doar cu
/// schițe), când `side` e 0 sau dacă parser-ul se oprește cu o panică.
pub fn part_picture(bytes: &[u8], side: u32) -> Option<PartPicture> {
    if side == 0 || bytes.is_empty() {
        return None;
    }
    // Pasul 1: citirea plasei. O eroare clasificată (fișier fără geometrie) întoarce `Err`;
    // o panică e prinsă de `catch_unwind` și devine tot `None`.
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        catpart::geometry::export::export_data(bytes)
    }))
    .ok()?
    .ok()?;
    if outcome.triangles.is_empty() {
        return None;
    }
    // Culorile proprii ale piesei, când parser-ul le găsește pentru fiecare triunghi.
    let colors = (outcome.tri_colors.len() == outcome.triangles.len())
        .then_some(outcome.tri_colors.as_slice());
    catch_unwind(AssertUnwindSafe(|| {
        render(&outcome.vertices, &outcome.triangles, colors, side)
    }))
    .ok()
    .flatten()
}

/// Desenează o plasă de triunghiuri în vederea izometrică (pașii 2–5 din descrierea modulului).
///
/// `vertices` sunt punctele în milimetri, `triangles` câte trei indici în `vertices`, iar
/// `colors` (opțional) culoarea fiecărui triunghi. Triunghiurile cu indici în afara listei sau
/// de arie zero sunt sărite. `None` când nu rămâne nimic de desenat.
pub fn render(
    vertices: &[(f64, f64, f64)],
    triangles: &[(u32, u32, u32)],
    colors: Option<&[[u8; 3]]>,
    side: u32,
) -> Option<PartPicture> {
    if side == 0 || vertices.is_empty() || triangles.is_empty() {
        return None;
    }
    let view = project(vertices)?;
    let big = side * SUPERSAMPLE;
    let mut canvas = Canvas::new(big);
    let light = normalized(LIGHT);
    let bounds = view_bounds(&view);
    let mut drawn = false;
    for (k, &(a, b, c)) in triangles.iter().enumerate() {
        let (Some(&pa), Some(&pb), Some(&pc)) = (
            view.get(a as usize),
            view.get(b as usize),
            view.get(c as usize),
        ) else {
            continue;
        };
        // Normala feței (perpendiculara pe ea), în coordonatele vederii.
        let n = cross(sub(pb, pa), sub(pc, pa));
        let len = dot(n, n).sqrt();
        if len == 0.0 || !len.is_finite() {
            continue;
        }
        // Lambert pe ambele fețe: o față văzută din spate primește aceeași lumină.
        let shade = AMBIENT + (1.0 - AMBIENT) * (dot(n, light) / len).abs();
        let base = colors
            .and_then(|c| c.get(k))
            .map_or(BASE_COLOR, |rgb| rgb.map(|v| f64::from(v) / 255.0));
        let rgb = base.map(|v| (v * shade * 255.0).round().clamp(0.0, 255.0) as u8);
        let fit = |p: [f64; 3]| view_to_canvas(p, &bounds, big);
        drawn |= canvas.triangle(fit(pa), fit(pb), fit(pc), rgb);
    }
    drawn.then(|| canvas.downsample(SUPERSAMPLE))
}

/// Rotește punctele în vederea izometrică și le mută cu centrul cutiei de încadrare în origine.
/// Rezultatul: `[x, y, adâncime]`, cu adâncimea mai mare pentru punctele mai apropiate.
fn project(vertices: &[(f64, f64, f64)]) -> Option<Vec<[f64; 3]>> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for &(x, y, z) in vertices {
        for (i, v) in [x, y, z].into_iter().enumerate() {
            lo[i] = lo[i].min(v);
            hi[i] = hi[i].max(v);
        }
    }
    if lo.iter().chain(&hi).any(|v| !v.is_finite()) {
        return None;
    }
    let mid = [0, 1, 2].map(|i| f64::midpoint(lo[i], hi[i]));
    // Rotire de 45° în jurul axei Z, apoi înclinare cu ~35,26° (unghiul vederii izometrice).
    let (s45, c45) = std::f64::consts::FRAC_PI_4.sin_cos();
    let (sp, cp) = 35.264_f64.to_radians().sin_cos();
    Some(
        vertices
            .iter()
            .map(|&(x, y, z)| {
                let (x, y, z) = (x - mid[0], y - mid[1], z - mid[2]);
                let (x1, y1) = (c45 * x - s45 * y, s45 * x + c45 * y);
                // Axa Z a piesei devine „în sus” pe ecran.
                let (x2, y2, z2) = (x1, z, -y1);
                [x2, cp * y2 - sp * z2, sp * y2 + cp * z2]
            })
            .collect(),
    )
}

/// Marginile vederii pe ecran: `[min x, min y, max x, max y]`.
fn view_bounds(view: &[[f64; 3]]) -> [f64; 4] {
    view.iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |b, p| {
            [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ]
        },
    )
}

/// Din coordonatele vederii în pixeli: piesa centrată, cât [`FILL`] din latură, `y` în jos.
fn view_to_canvas(p: [f64; 3], b: &[f64; 4], big: u32) -> [f64; 3] {
    let extent = (b[2] - b[0]).max(b[3] - b[1]);
    let size = f64::from(big);
    let scale = if extent > 0.0 {
        size * FILL / extent
    } else {
        1.0
    };
    let (mx, my) = (f64::midpoint(b[0], b[2]), f64::midpoint(b[1], b[3]));
    [
        (p[0] - mx) * scale + size / 2.0,
        size / 2.0 - (p[1] - my) * scale,
        p[2],
    ]
}

/// Pânza de desen: culoarea și adâncimea fiecărui pixel.
struct Canvas {
    side: usize,
    /// Adâncimea celui mai apropiat punct desenat în fiecare pixel (−∞ = gol).
    depth: Vec<f64>,
    /// Culoarea fiecărui pixel, RGBA.
    rgba: Vec<[u8; 4]>,
}

impl Canvas {
    fn new(side: u32) -> Self {
        let n = side as usize * side as usize;
        Self {
            side: side as usize,
            depth: vec![f64::NEG_INFINITY; n],
            rgba: vec![[0; 4]; n],
        }
    }

    /// Desenează un triunghi plin, cu test de adâncime. `true` dacă a acoperit măcar un pixel.
    fn triangle(&mut self, a: [f64; 3], b: [f64; 3], c: [f64; 3], rgb: [u8; 3]) -> bool {
        // Aria (dublă, cu semn) decide dacă triunghiul are suprafață pe ecran.
        let area = edge(a, b, c);
        if area == 0.0 || !area.is_finite() {
            return false;
        }
        // Dreptunghiul de pixeli care cuprinde triunghiul, tăiat la marginile pânzei.
        let max = (self.side - 1) as f64;
        let x0 = a[0].min(b[0]).min(c[0]).floor().clamp(0.0, max) as usize;
        let x1 = a[0].max(b[0]).max(c[0]).ceil().clamp(0.0, max) as usize;
        let y0 = a[1].min(b[1]).min(c[1]).floor().clamp(0.0, max) as usize;
        let y1 = a[1].max(b[1]).max(c[1]).ceil().clamp(0.0, max) as usize;
        let mut hit = false;
        for y in y0..=y1 {
            for x in x0..=x1 {
                // Centrul pixelului și „coordonatele baricentrice”: cât de aproape e de fiecare
                // vârf. Toate trei ≥ 0 înseamnă că pixelul e în interiorul triunghiului.
                let p = [x as f64 + 0.5, y as f64 + 0.5, 0.0];
                let w0 = edge(b, c, p) / area;
                let w1 = edge(c, a, p) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                // Adâncimea în acest pixel, amestecată din adâncimile vârfurilor.
                let z = w0 * a[2] + w1 * b[2] + w2 * c[2];
                let i = y * self.side + x;
                if z > self.depth[i] {
                    self.depth[i] = z;
                    self.rgba[i] = [rgb[0], rgb[1], rgb[2], 255];
                    hit = true;
                }
            }
        }
        hit
    }

    /// Micșorează pânza de `factor` ori, făcând media fiecărui grup de `factor`×`factor` pixeli.
    /// Media se face pe culori ponderate cu opacitatea, ca marginile să nu capete un halou închis.
    fn downsample(&self, factor: u32) -> PartPicture {
        let f = factor.max(1) as usize;
        let out = self.side / f;
        let mut rgba = Vec::with_capacity(out * out * 4);
        for y in 0..out {
            for x in 0..out {
                let mut sum = [0u32; 4];
                for dy in 0..f {
                    for dx in 0..f {
                        let p = self.rgba[(y * f + dy) * self.side + x * f + dx];
                        let alpha = u32::from(p[3]);
                        for k in 0..3 {
                            sum[k] += u32::from(p[k]) * alpha;
                        }
                        sum[3] += alpha;
                    }
                }
                let count = (f * f) as u32;
                // Fără niciun pixel acoperit (opacitate totală 0), pixelul rămâne transparent.
                let color = |k: usize| sum[k].checked_div(sum[3]).unwrap_or(0) as u8;
                let pixel = [color(0), color(1), color(2), (sum[3] / count) as u8];
                rgba.extend_from_slice(&pixel);
            }
        }
        PartPicture {
            width: out as u32,
            height: out as u32,
            rgba,
        }
    }
}

/// De ce parte a dreptei `a`→`b` e punctul `p` (dublul ariei triunghiului `a`, `b`, `p`).
fn edge(a: [f64; 3], b: [f64; 3], p: [f64; 3]) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalized(v: [f64; 3]) -> [f64; 3] {
    let len = dot(v, v).sqrt();
    v.map(|x| x / len)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Puncte și triunghiuri, ca la ieșirea parser-ului.
    type Mesh = (Vec<(f64, f64, f64)>, Vec<(u32, u32, u32)>);

    /// Un cub de 10 mm, din 12 triunghiuri.
    fn cube() -> Mesh {
        let v = vec![
            (0.0, 0.0, 0.0),
            (10.0, 0.0, 0.0),
            (10.0, 10.0, 0.0),
            (0.0, 10.0, 0.0),
            (0.0, 0.0, 10.0),
            (10.0, 0.0, 10.0),
            (10.0, 10.0, 10.0),
            (0.0, 10.0, 10.0),
        ];
        let t = vec![
            (0, 2, 1),
            (0, 3, 2),
            (4, 5, 6),
            (4, 6, 7),
            (0, 1, 5),
            (0, 5, 4),
            (1, 2, 6),
            (1, 6, 5),
            (2, 3, 7),
            (2, 7, 6),
            (3, 0, 4),
            (3, 4, 7),
        ];
        (v, t)
    }

    fn pixel(p: &PartPicture, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * p.width + x) * 4) as usize;
        [p.rgba[i], p.rgba[i + 1], p.rgba[i + 2], p.rgba[i + 3]]
    }

    #[test]
    fn a_cube_fills_the_middle_and_leaves_the_corners_transparent() {
        let (v, t) = cube();
        let p = render(&v, &t, None, 64).unwrap();
        assert_eq!((p.width, p.height, p.rgba.len()), (64, 64, 64 * 64 * 4));
        assert_eq!(pixel(&p, 32, 32)[3], 255, "the middle is the part");
        assert_eq!(pixel(&p, 0, 0)[3], 0, "a corner is background");
        assert_eq!(pixel(&p, 63, 63)[3], 0);
    }

    #[test]
    fn the_three_visible_faces_get_different_shades() {
        // Vederea izometrică arată trei fețe ale cubului (sus, stânga, dreapta), fiecare altfel
        // luminată: printre pixelii complet opaci sunt cel puțin trei nuanțe.
        let (v, t) = cube();
        let p = render(&v, &t, None, 96).unwrap();
        let mut shades = std::collections::BTreeMap::new();
        for px in p.rgba.chunks_exact(4).filter(|px| px[3] == 255) {
            *shades.entry([px[0], px[1], px[2]]).or_insert(0u32) += 1;
        }
        let big_faces = shades.values().filter(|&&n| n > 200).count();
        assert!(big_faces >= 3, "{shades:?}");
    }

    #[test]
    fn own_colors_are_used_when_given() {
        let (v, t) = cube();
        let red = vec![[255, 0, 0]; t.len()];
        let p = render(&v, &t, Some(&red), 64).unwrap();
        let mid = pixel(&p, 32, 32);
        assert!(mid[0] > 0 && mid[1] == 0 && mid[2] == 0, "{mid:?}");
    }

    #[test]
    fn bad_input_draws_nothing() {
        let (v, _) = cube();
        assert!(render(&v, &[], None, 64).is_none());
        assert!(
            render(&v, &[(0, 1, 99)], None, 64).is_none(),
            "index past the points"
        );
        assert!(render(&v, &[(0, 0, 1)], None, 64).is_none(), "zero area");
        assert!(render(&[], &[(0, 1, 2)], None, 64).is_none());
        assert!(render(&v, &[(0, 1, 2)], None, 0).is_none());
        let nan = vec![(f64::NAN, 0.0, 0.0), (1.0, 0.0, 0.0), (0.0, 1.0, 0.0)];
        assert!(render(&nan, &[(0, 1, 2)], None, 64).is_none());
    }

    #[test]
    fn garbage_is_not_a_part() {
        assert!(part_picture(b"", 64).is_none());
        assert!(part_picture(b"not a CATIA file at all", 64).is_none());
        let mut fake = b"V5_CFV2".to_vec();
        fake.extend(std::iter::repeat_n(0xA5u8, 4096));
        assert!(part_picture(&fake, 64).is_none());
    }
}
