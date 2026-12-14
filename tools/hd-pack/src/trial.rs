//! `try`: some textures' copies made several ways and laid out side by side, for settling how
//! copies are made by looking at them.

use crate::clean::Treatment;
use crate::scan::Found;
use crate::upscale::{self, Rgba, Upscaler};
use crate::{fidelity, models, nets, sheet};
use burn::tensor::Device;
use std::collections::HashMap;
use std::path::Path;

/// One way of making a copy: the models that draw it (`rule` for the build's own way) and
/// the treatment.
pub struct Variant {
    pub label: String,
    pub model: String,
    pub treatment: Treatment,
}

impl Variant {
    /// `label=model:turns:gate:gate floor:range:range floor:dither`, the floors in 255ths, `-`
    /// for no gate or no range limit; what is left off is as the network draws it. The model
    /// is `rule` (the build's way: its networks, the second faithful one among them;
    /// `rule+model` has one more network agree), `gentle` (the same held closer to the smooth
    /// enlargement), `smooth` (no network) or models joined by `+` (what they agree on, and
    /// nothing else of the build's way), and may be followed by `/` and the models for
    /// transparency in the same form.
    pub fn parse(text: &str) -> Result<Variant, String> {
        let (label, spec) = text.split_once('=').ok_or_else(|| format!("{text}: expected label=model:turns:gate:floor:range:floor"))?;
        let mut parts = spec.split(':');
        let model = parts.next().filter(|m| !m.is_empty()).unwrap_or("rule").to_string();
        let mut number = |default: f32| -> Result<f32, String> {
            match parts.next() {
                None | Some("") => Ok(default),
                Some("-") => Ok(f32::INFINITY),
                Some(v) => v.parse().map_err(|_| format!("{text}: {v} is not a number")),
            }
        };
        let turns = number(1.0)? as usize;
        let (gate, gate_floor, range, range_floor) = (number(f32::INFINITY)?, number(0.0)? / 255.0, number(f32::INFINITY)?, number(0.0)? / 255.0);
        let dither = number(0.0)?;
        Ok(Variant { label: label.to_string(), model, treatment: Treatment { turns, dither, gate, gate_floor, range, range_floor } })
    }
}

/// Makes each of `picked`'s copies each of the `variants`' ways and writes them to `out`: every
/// copy whole (`<key>-<column>.png`, column 0 the original drawn larger as the console would,
/// column 1 the copy in `pack` when there is one), sheets of `rows` textures cut to their
/// busiest 64 texels, and `index.tsv` naming each sheet's rows.
pub fn run(picked: &[&Found], variants: &[Variant], pack: Option<&Path>, models_dir: &Path, out: &Path, rows: usize, device: &Device) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut loaded: HashMap<&str, nets::Net> = HashMap::new();
    if rows == 0 {
        return Err("--rows must be at least 1".into());
    }
    let mut wanted: Vec<&str> = vec![models::DEFAULT, models::DEFAULT_DRAWN, models::DEFAULT_ALPHA, models::DEFAULT_AGREEING];
    wanted.extend(variants.iter().flat_map(|v| v.model.split(['+', '/'])).filter(|m| !m.is_empty() && !["smooth", "rule", "gentle"].contains(m)));
    for id in wanted {
        if !loaded.contains_key(id) {
            let model = models::find(id).ok_or_else(|| format!("unknown model {id}"))?;
            let weights = crate::weights::Weights::load(&models_dir.join(model.file))?;
            loaded.insert(model.id, nets::Net::load(&weights, device)?);
        }
    }
    let mut index = String::new();
    let mut columns: Vec<String> = vec!["original".into()];
    columns.extend(pack.map(|_| "pack".to_string()));
    columns.extend(variants.iter().map(|v| v.label.clone()));
    index += &format!("# columns: {}\n", columns.join(", "));
    for (n, chunk) in picked.chunks(rows).enumerate() {
        let mut s = sheet::Sheet::new();
        for (r, f) in chunk.iter().enumerate() {
            let t = &f.texture;
            let wrap = (t.wrap_s, t.wrap_t);
            let original = upscale::decode_level(t, 0);
            let kind = upscale::kind_of(t, &f.uses, &original);
            let mut row = vec![upscale::bilinear(&original, 4, wrap)];
            if let Some(pack) = pack {
                row.push(crate::audit::copy_of(pack, f).unwrap_or_else(|| blank(&original)));
            }
            let mut notes = Vec::new();
            for v in variants {
                let up = Upscaler {
                    net: &loaded[models::DEFAULT],
                    drawn_net: &loaded[models::DEFAULT_DRAWN],
                    alpha_net: &loaded[models::DEFAULT_ALPHA],
                    device,
                    pad: 16,
                    tile: 256,
                    treatment: v.treatment,
                    // The build's second faithful network, and any more the way names.
                    agreeing: [models::DEFAULT_AGREEING]
                        .into_iter()
                        .chain(v.model.split('+').skip(1).filter(|m| !m.is_empty() && *m != models::DEFAULT_AGREEING))
                        .map(|m| &loaded[m])
                        .collect(),
                };
                let cleaned = up.cleaned(&original, kind, wrap);
                let first = v.model.split('+').next().unwrap_or("");
                let copy = if first == "rule" || first == "gentle" {
                    up.make(&original, kind, wrap, if first == "rule" { upscale::Make::Network } else { upscale::Make::Gentle })
                } else {
                    let nets = |list: &str| -> Vec<&nets::Net> { list.split('+').filter(|m| !m.is_empty() && *m != "smooth").map(|m| &loaded[m]).collect() };
                    let (colour, alpha) = v.model.split_once('/').unwrap_or((v.model.as_str(), models::DEFAULT_ALPHA));
                    up.upscale_with(&original, kind, wrap, &nets(colour), &nets(alpha))
                };
                let m = fidelity::measure(&cleaned, &copy, wrap);
                notes.push(format!("{} kept {:.2} excess {:.1}", v.label, m.kept, m.excess));
                row.push(fidelity::true_to(&cleaned, copy.clone(), kind, wrap).unwrap_or(copy));
            }
            for (c, img) in row.iter().enumerate() {
                sheet::write_png(&out.join(format!("{:016x}-{c}.png", f.key)), img)?;
            }
            let (x, y, w, h) = sheet::busiest_window(&original, 64);
            s.push_row(row.iter().map(|i| sheet::crop(i, x * 4, y * 4, w * 4, h * 4)).collect());
            index += &format!("{n:03}\t{}\t{:016x}\t{}|{} fmt {} {}x{} wrap {:?}/{:?}\t{}\n", r + 1, f.key, t.source, t.name, t.format, t.width, t.height, t.wrap_s, t.wrap_t, notes.join("; "));
        }
        sheet::write_png(&out.join(format!("sheet-{n:03}.png")), &s.render())?;
        eprintln!("sheet {n}: {} textures", chunk.len());
    }
    std::fs::write(out.join("index.tsv"), index).map_err(|e| e.to_string())
}

/// A clear picture four times `original`'s size, for a copy the pack does not have.
fn blank(original: &Rgba) -> Rgba {
    Rgba { width: original.width * 4, height: original.height * 4, pixels: vec![0; (original.width * original.height * 64) as usize] }
}
