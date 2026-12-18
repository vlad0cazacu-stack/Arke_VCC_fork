//! Fișiere STEP (`.stp`, `.step`): o imagine 3D a piesei sau a ansamblului, fără un program CAD.
//!
//! VCC fork. Cum funcționează, pe scurt:
//!
//! 1. **Citirea.** Biblioteca `step2glb` (fork-ul `vlad0cazacu-stack/step2glb__`, licență MIT,
//!    scrisă în Rust) citește textul STEP: piesele, cum sunt așezate în ansamblu și suprafețele
//!    lor exacte (plane, cilindri, conuri, sfere, tori, NURBS).
//! 2. **Triangularea.** Tot ea transformă fiecare față într-o rețea de triunghiuri și pune
//!    fiecare piesă la locul ei în ansamblu. Precizia e aleasă după mărimea modelului (vezi
//!    [`deflection_for`]): pentru o imagine mică nu e nevoie de mai mult.
//! 3. **Desenarea.** Triunghiurile trec prin același desenator ca piesele CATIA
//!    ([`crate::catia::render`]): vedere izometrică, z-buffer, umbrire, fundal transparent.
//!    Culorile salvate în fișier (de exemplu verdele unei plăci electronice) sunt păstrate.
//!
//! **Siguranță.** Fișierele vin de la oricine:
//!
//! - `step2glb` e scris în Rust; un fișier stricat poate cel mult să provoace o „panică”, prinsă
//!   aici cu `catch_unwind`. Fișierul își păstrează atunci iconița obișnuită.
//! - Fișierele mai mari de `MAX_STEP_SOURCE` (în `arke_core::filetype`) nu sunt citite deloc.
//! - Un model cu prea multe triunghiuri ([`MAX_TRIANGLES`]) nu e desenat.
//! - Verificare de bun-simț ([`MAX_GROWTH`]): dacă triunghiurile ies mult mai mari decât
//!   punctele din fișier, triangularea a greșit undeva și nu arătăm o imagine greșită.
//! - Biblioteca nu conține cod de rețea; paza din build (`tools/vcc/net_guard.py`) verifică asta
//!   la fiecare compilare.

use std::panic::{AssertUnwindSafe, catch_unwind};

use step2glb::hierarchy;
use step2glb::merge::{self, MergeOptions};
use step2glb::model::{self, TessParams};
use step2glb::step::StepFile;
use step2glb::styles;
use step2glb::tessellate::{Ctx, TessStats};

use crate::catia::{PartPicture, render};

/// Cel mai mare număr de triunghiuri desenat. Peste el, modelul e prea greu pentru o imagine
/// mică și își păstrează iconița.
pub const MAX_TRIANGLES: usize = 4_000_000;

/// De câte ori pot ieși triunghiurile mai mari decât punctele din fișier (vezi
/// [`points_extent`]) înainte să considerăm că triangularea a greșit.
const MAX_GROWTH: f64 = 6.0;

/// Unghiul maxim dintre două triunghiuri vecine pe o suprafață curbă, în grade: 35° pentru
/// miniaturile din listă (câteva sute de pixeli), 18° pentru imaginea mare din panoul de preview,
/// unde fețele unui cilindru s-ar vedea.
const MAX_ANGLE_SMALL_DEG: f64 = 35.0;
const MAX_ANGLE_LARGE_DEG: f64 = 18.0;

/// De la ce latură (în pixeli) imaginea e „mare” și primește triunghiuri mai fine.
const LARGE_SIDE: u32 = 400;

/// Imaginea 3D a unui fișier STEP, într-un pătrat cu latura `side` pixeli.
///
/// `bytes` este conținutul întreg al fișierului. Întoarce `None` când fișierul nu se poate citi,
/// nu conține suprafețe, are prea multe triunghiuri, nu trece verificarea de bun-simț, când
/// `side` e 0 sau dacă biblioteca se oprește cu o panică.
pub fn step_picture(bytes: &[u8], side: u32) -> Option<PartPicture> {
    if side == 0 || bytes.is_empty() {
        return None;
    }
    let (vertices, triangles, colors) =
        catch_unwind(AssertUnwindSafe(|| mesh(bytes, side))).ok()??;
    catch_unwind(AssertUnwindSafe(|| {
        render(&vertices, &triangles, Some(&colors), side)
    }))
    .ok()
    .flatten()
}

/// Punctele, triunghiurile (câte trei indici) și culoarea fiecărui triunghi.
type Mesh = (Vec<(f64, f64, f64)>, Vec<(u32, u32, u32)>, Vec<[u8; 3]>);

/// Pașii 1 și 2: citirea și triangularea, cu piesele la locul lor în ansamblu, cât de fin cere o
/// imagine cu latura `side`. Coordonatele rămân în unitatea fișierului (desenatorul scalează
/// oricum la mărimea imaginii).
fn mesh(bytes: &[u8], side: u32) -> Option<Mesh> {
    let sf = StepFile::parse(bytes.to_vec()).ok()?;
    let extent = points_extent(&sf)?;
    // Câți metri are o unitate a fișierului; milimetri când fișierul nu spune.
    let file_unit_scale = model::file_length_scale(&sf).unwrap_or(0.001);
    let max_angle = if side >= LARGE_SIDE {
        MAX_ANGLE_LARGE_DEG
    } else {
        MAX_ANGLE_SMALL_DEG
    };
    let tp = TessParams {
        deflection: deflection_for(extent, side),
        max_angle: max_angle.to_radians(),
    };
    let colors = styles::build_color_map(&sf);
    let assembly = hierarchy::build(&sf);
    let cx = Ctx {
        sf: &sf,
        tp: &tp,
        colors: &colors,
        // Un singur fir: miniaturile se fac deja câte una pe fiecare fir de fundal.
        threads: 1,
    };
    let options = MergeOptions {
        unit_scale: 1.0,
        file_unit_scale,
        rotate_z_up: false,
        optimize: false,
        drop_normals: true,
        cleanup: None,
        simplify: None,
    };
    let mut stats = TessStats::default();
    let (merged, _) = merge::build(&cx, &assembly, options, &mut stats, &mut |_| {});

    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    let mut tri_colors = Vec::new();
    for (color, part) in merged.meshes() {
        // Liniile (geometrie din fire, fără fețe) nu se desenează.
        if part.lines {
            continue;
        }
        let first = u32::try_from(vertices.len()).ok()?;
        vertices.extend(part.positions.chunks_exact(3).map(|p| (p[0], p[1], p[2])));
        let rgb = color.map_or(DEFAULT_RGB, |c| {
            [c[0], c[1], c[2]].map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
        });
        for t in part.indices.chunks_exact(3) {
            triangles.push((first + t[0], first + t[1], first + t[2]));
            tri_colors.push(rgb);
        }
        if triangles.len() > MAX_TRIANGLES {
            return None;
        }
    }
    if triangles.is_empty() || !sane(&vertices, extent) {
        return None;
    }
    Some((vertices, triangles, tri_colors))
}

/// Culoarea pieselor fără culoare proprie: aceeași ca la piesele CATIA.
const DEFAULT_RGB: [u8; 3] = [140, 173, 209];

/// Cât se poate abate triangularea de la suprafața exactă, în unitatea fișierului: cam o
/// jumătate de pixel din imagine (mărimea modelului împărțită la dublul laturii), între o
/// cincisutime și o două-miime din model. Destul pentru imagine și mult mai repede decât
/// precizia unui export.
fn deflection_for(extent: f64, side: u32) -> f64 {
    let steps = (f64::from(side) * 2.0).clamp(500.0, 2000.0);
    (extent / steps).max(1e-6)
}

/// Mărimea fișierului în unitatea lui: diagonala cutiei care cuprinde toate punctele scrise în
/// el (colțuri, centre, puncte de control). Nu ține cont de pozițiile pieselor în ansamblu, deci
/// e doar o măsură aproximativă, folosită pentru precizie și pentru verificarea de bun-simț.
/// `None` când fișierul n-are niciun punct.
fn points_extent(sf: &StepFile) -> Option<f64> {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for &id in sf.of_type("CARTESIAN_POINT") {
        let Some(p) = model::cartesian_point(sf, id) else {
            continue;
        };
        for (i, v) in [p.x, p.y, p.z].into_iter().enumerate() {
            if v.is_finite() {
                lo[i] = lo[i].min(v);
                hi[i] = hi[i].max(v);
            }
        }
    }
    let diagonal = diagonal(lo, hi);
    (diagonal.is_finite() && diagonal > 0.0).then_some(diagonal)
}

/// Verificarea de bun-simț: triunghiurile nu pot ieși de multe ori mai mari decât punctele din
/// fișier. Când se întâmplă (o suprafață triangulată întreagă în locul bucății ei), imaginea ar
/// fi greșită, așa că nu o arătăm.
fn sane(vertices: &[(f64, f64, f64)], extent: f64) -> bool {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for &(x, y, z) in vertices {
        for (i, v) in [x, y, z].into_iter().enumerate() {
            if !v.is_finite() {
                return false;
            }
            lo[i] = lo[i].min(v);
            hi[i] = hi[i].max(v);
        }
    }
    let size = diagonal(lo, hi);
    size.is_finite() && size <= extent * MAX_GROWTH
}

/// Diagonala cutiei cu colțurile `lo` și `hi`.
fn diagonal(lo: [f64; 3], hi: [f64; 3]) -> f64 {
    let d = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un cub de 20 mm, cu o gaură cilindrică de Ø8 prin el, exportat din Open CASCADE (AP214).
    const BLOCK: &[u8] = include_bytes!("../tests/data/block_with_hole.step");

    #[test]
    fn a_step_part_is_drawn() {
        let picture = step_picture(BLOCK, 64).expect("picture");
        assert_eq!((picture.width, picture.height), (64, 64));
        assert_eq!(picture.rgba.len(), 64 * 64 * 4);
        // Ceva desenat (opac) și fundal transparent pe margini.
        assert!(picture.rgba.chunks_exact(4).any(|p| p[3] == 255));
        assert_eq!(picture.rgba[3], 0);
    }

    #[test]
    fn the_mesh_keeps_the_real_size() {
        let (vertices, triangles, colors) = mesh(BLOCK, 64).expect("mesh");
        assert_eq!(triangles.len(), colors.len());
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for &(x, y, z) in &vertices {
            for (i, v) in [x, y, z].into_iter().enumerate() {
                lo[i] = lo[i].min(v);
                hi[i] = hi[i].max(v);
            }
        }
        for i in 0..3 {
            assert!(
                (hi[i] - lo[i] - 20.0).abs() < 1e-6,
                "side {i}: {}",
                hi[i] - lo[i]
            );
        }
    }

    #[test]
    fn bad_input_draws_nothing() {
        assert!(step_picture(b"", 64).is_none());
        assert!(step_picture(BLOCK, 0).is_none());
        assert!(step_picture(b"not a STEP file at all", 64).is_none());
        let header_only = b"ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n";
        assert!(step_picture(header_only, 64).is_none());
        // Tăiat la jumătate: fără panică, cel mult o imagine a ce a rămas.
        let _ = step_picture(&BLOCK[..BLOCK.len() / 2], 64);
    }

    #[test]
    fn a_blown_up_mesh_is_refused() {
        let small = [(0.0, 0.0, 0.0), (1.0, 1.0, 1.0)];
        assert!(sane(&small, 2.0));
        let huge = [(0.0, 0.0, 0.0), (100.0, 100.0, 100.0)];
        assert!(!sane(&huge, 2.0));
        assert!(!sane(&[(f64::NAN, 0.0, 0.0), (1.0, 1.0, 1.0)], 2.0));
    }
}
